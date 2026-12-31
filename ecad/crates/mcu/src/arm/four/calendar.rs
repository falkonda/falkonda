//! The clock with a battery of an STM32F4: time and date, two alarms, a beat that wakes the chip, and words that stay.
//! It goes on while everything else stands still, so its moments are seconds.

const DAY: i64 = 86_400;

const INIT: u32 = 1 << 7;
const ALARM: u32 = 1 << 8;
const WAKES: u32 = 1 << 10;

/// Lines of the edges that the program can listen to.
pub const ALARM_LINE: u32 = 17;
pub const WAKE_LINE: u32 = 22;

#[derive(Clone, Debug)]
pub struct Calendar {
    control: u32,
    status: u32,
    divider: u32,
    beat: u32,
    alarms: [u32; 2],
    parts: [u32; 2],
    trims: u32,
    other: u32,
    pub words: [u32; 20],
    keys: usize,
    is_open: bool,
    /// The time and date as they are set while it stands still.
    set: [u32; 2],
    /// A moment, and the seconds since the year 2000 at it.
    since: (f64, f64),
    /// By how much the day of the week is off, as the program can set any.
    week: i64,
    /// How fast it is fed, or 0.
    hz: f64,
    next_alarm: [f64; 2],
    next_beat: f64,
}

fn of_bcd(value: u32) -> u32 {
    (value >> 4 & 15) * 10 + (value & 15)
}

fn to_bcd(value: u32) -> u32 {
    value / 10 << 4 | value % 10
}

/// Days since the beginning of 2000, every fourth year being a long one.
fn days_of(year: u32, month: u32, day: u32) -> i64 {
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][(month.clamp(1, 12) - 1) as usize];
    let long = u32::from(year % 4 == 0 && month > 2);
    i64::from(year * 365 + year.div_ceil(4) + before + long + day.max(1) - 1)
}

fn date_of(days: i64) -> (u32, u32, u32) {
    let days = days.rem_euclid(36_525);
    let year = (0..100).rev().find(|y| days_of(*y, 1, 1) <= days).unwrap_or(0);
    let month = (1..=12).rev().find(|m| days_of(year, *m, 1) <= days).unwrap_or(1);
    (year, month, (days - days_of(year, month, 1)) as u32 + 1)
}

impl Calendar {
    pub fn new() -> Calendar {
        Calendar {
            control: 0,
            status: 0,
            divider: 0x007F_00FF,
            beat: 0xFFFF,
            alarms: [0; 2],
            parts: [0; 2],
            trims: 0,
            other: 0,
            words: [0; 20],
            keys: 0,
            is_open: false,
            set: [0, 0x2101],
            since: (0.0, 0.0),
            // The first day of 2000 was a Saturday, but this clock begins with a Monday.
            week: 0,
            hz: 0.0,
            next_alarm: [f64::INFINITY; 2],
            next_beat: f64::INFINITY,
        }
    }

    fn step(&self) -> f64 {
        f64::from((self.divider >> 16 & 0x7F) + 1) * f64::from((self.divider & 0x7FFF) + 1)
    }

    /// Seconds since 2000.
    fn seconds(&self, now: f64) -> f64 {
        if self.status & INIT != 0 {
            return self.since.1;
        }
        self.since.1 + (now - self.since.0).max(0.0) * self.hz / self.step()
    }

    /// The moment at which it shows so many seconds.
    fn moment(&self, seconds: f64) -> f64 {
        self.since.0 + (seconds - self.since.1) * self.step() / self.hz
    }

    /// It is fed with another clock from now on.
    pub fn feed(&mut self, hz: f64, now: f64) {
        if hz != self.hz {
            self.since = (now, self.seconds(now));
            self.hz = hz;
            self.plan(now);
        }
    }

    pub fn is_on(&self) -> bool {
        self.hz > 0.0
    }

    fn time(&self, seconds: i64) -> u32 {
        let s = seconds.rem_euclid(DAY) as u32;
        let (hour, is_late) = match (self.control & 1 << 6 != 0, s / 3600) {
            (false, h) => (h, 0),
            (true, h) => ((h + 11) % 12 + 1, u32::from(h >= 12)),
        };
        is_late << 22 | to_bcd(hour) << 16 | to_bcd(s / 60 % 60) << 8 | to_bcd(s % 60)
    }

    fn date(&self, seconds: i64) -> u32 {
        let days = seconds.div_euclid(DAY);
        let (year, month, day) = date_of(days);
        let week = (days + self.week).rem_euclid(7) as u32 + 1;
        to_bcd(year) << 16 | week << 13 | to_bcd(month) << 8 | to_bcd(day)
    }

    fn second_of_day(&self, time: u32) -> i64 {
        let hour = of_bcd(time >> 16 & 0x3F);
        let hour = if self.control & 1 << 6 != 0 { hour % 12 + 12 * (time >> 22 & 1) } else { hour };
        i64::from(hour * 3600 + of_bcd(time >> 8 & 0x7F) * 60 + of_bcd(time & 0x7F))
    }

    /// The time that was set counts from now on.
    fn begin(&mut self, now: f64) {
        let [time, date] = self.set;
        let days = days_of(of_bcd(date >> 16 & 0xFF), of_bcd(date >> 8 & 0x1F), of_bcd(date & 0x3F));
        self.week = i64::from((date >> 13 & 7).max(1)) - 1 - days;
        self.since = (now, (days * DAY + self.second_of_day(time)) as f64);
        self.plan(now);
    }

    /// The next second after one at which an alarm goes off.
    fn after(&self, alarm: u32, second: i64) -> Option<i64> {
        let counts = |bit: u32| alarm >> bit & 1 == 0;
        let want = self.second_of_day(alarm & 0x7F_7F7F);
        let of_week = alarm & 1 << 30 != 0;
        for day in second.div_euclid(DAY)..=second.div_euclid(DAY) + 62 {
            let (_, _, date) = date_of(day);
            let week = (day + self.week).rem_euclid(7) as u32 + 1;
            let wished = if of_week { alarm >> 24 & 15 } else { of_bcd(alarm >> 24 & 0x3F) };
            if counts(31) && wished != if of_week { week } else { date } {
                continue;
            }
            for hour in (0..24).filter(|h| !counts(23) || want / 3600 == *h) {
                for minute in (0..60).filter(|m| !counts(15) || want / 60 % 60 == *m) {
                    let from = day * DAY + hour * 3600 + minute * 60;
                    if from + 59 <= second {
                        continue;
                    }
                    let found = (from..from + 60).find(|s| *s > second && (!counts(7) || s - from == want % 60));
                    if found.is_some() {
                        return found;
                    }
                }
            }
        }
        None
    }

    /// Finds out when something happens next.
    fn plan(&mut self, now: f64) {
        for k in 0..2 {
            let is_on = self.control >> (8 + k) & 1 != 0 && self.is_on() && self.status & INIT == 0;
            // An alarm can come within its second.
            let steps = f64::from((self.divider & 0x7FFF) + 1);
            let is_within = self.parts[k] >> 24 & 15 != 0;
            let late = if is_within { (steps - 1.0 - f64::from(self.parts[k] & 0x7FFF)).max(0.0) / steps } else { 0.0 };
            let second = (self.seconds(now) - late + 1e-7).floor() as i64;
            let next = is_on.then(|| self.after(self.alarms[k], second)).flatten();
            self.next_alarm[k] = next.map_or(f64::INFINITY, |s| self.moment(s as f64 + late));
        }
        if self.control >> 10 & 1 == 0 || !self.is_on() {
            self.next_beat = f64::INFINITY;
        } else if self.next_beat == f64::INFINITY {
            self.next_beat = now + self.beat_length();
        }
    }

    fn beat_length(&self) -> f64 {
        let count = f64::from(self.beat & 0xFFFF) + 1.0;
        match self.control & 7 {
            k @ 0..=3 => count * f64::from(16 >> k) / self.hz,
            4 | 5 => count * self.step() / self.hz,
            _ => (count + 65536.0) * self.step() / self.hz,
        }
    }

    pub fn next(&self) -> f64 {
        self.next_alarm[0].min(self.next_alarm[1]).min(self.next_beat)
    }

    /// Does what is due, and gives the lines that it pulls.
    pub fn look(&mut self, now: f64) -> u32 {
        let mut lines = 0;
        let mut is_other = false;
        for k in 0..2 {
            if self.next_alarm[k] <= now {
                self.status |= ALARM << k;
                lines |= (self.control >> (12 + k) & 1) << ALARM_LINE;
                is_other = true;
            }
        }
        while self.next_beat <= now {
            self.status |= WAKES;
            lines |= (self.control >> 14 & 1) << WAKE_LINE;
            self.next_beat += self.beat_length().max(1e-6);
        }
        if is_other {
            self.plan(now);
        }
        lines
    }

    pub fn read(&self, at: u32, now: f64) -> u32 {
        let seconds = self.seconds(now) + 1e-9;
        let whole = seconds.floor() as i64;
        match at {
            0x00 if self.status & INIT != 0 => self.set[0],
            0x04 if self.status & INIT != 0 => self.set[1],
            0x00 => self.time(whole),
            0x04 => self.date(whole),
            0x08 => self.control,
            0x0C => {
                let off = |k: u32| u32::from(self.control >> k & 1 == 0);
                let is_set = u32::from(date_of(whole.div_euclid(DAY)).0 != 0) << 4;
                off(8) | off(9) << 1 | off(10) << 2 | is_set | 1 << 5 | (self.status & INIT) >> 1 | self.status
            }
            0x10 => self.divider,
            0x14 => self.beat,
            0x18 => self.trims,
            0x1C | 0x20 => self.alarms[(at as usize - 0x1C) / 4],
            0x28 => {
                let steps = f64::from((self.divider & 0x7FFF) + 1);
                (steps - 1.0 - (seconds.fract() * steps).floor()).max(0.0) as u32
            }
            0x3C => self.trims >> 16,
            0x40 => self.other,
            0x44 | 0x48 => self.parts[(at as usize - 0x44) / 4],
            0x50..=0x9C => self.words[(at as usize - 0x50) / 4],
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, value: u32, now: f64) {
        match at {
            0x24 => {
                self.keys = match (self.keys, value & 0xFF) {
                    (_, 0xCA) => 1,
                    (1, 0x53) => 2,
                    _ => 0,
                };
                self.is_open = self.keys == 2 || self.is_open && self.keys == 1;
                return;
            }
            0x50..=0x9C => {
                self.words[(at as usize - 0x50) / 4] = value;
                return;
            }
            // Flags that have been seen can be taken away at any time.
            0x0C => self.status &= value | !0x3F00,
            0x40 => {
                self.other = value;
                return;
            }
            _ => {}
        }
        if !self.is_open {
            return;
        }
        match at {
            0x00 => self.set[0] = value & 0x7F_7F7F,
            0x04 => self.set[1] = value & 0xFF_FF3F,
            0x08 => {
                self.control = value & 0x00FC_FFFF;
                if value & 3 << 16 != 0 {
                    // An hour more, or one less.
                    let more = if value & 1 << 16 != 0 { 3600.0 } else { -3600.0 };
                    self.since = (now, self.seconds(now) + more);
                }
            }
            0x0C => {
                let was = self.status & INIT != 0;
                if value & INIT != 0 && !was {
                    let whole = self.seconds(now).floor();
                    self.set = [self.time(whole as i64), self.date(whole as i64)];
                    self.since = (now, whole);
                    self.status |= INIT;
                } else if value & INIT == 0 && was {
                    self.status &= !INIT;
                    self.begin(now);
                }
            }
            0x10 => {
                let seconds = self.seconds(now);
                self.divider = value & 0x007F_7FFF;
                self.since = (now, seconds);
            }
            0x14 => {
                self.beat = value & 0xFFFF;
                self.next_beat = f64::INFINITY;
            }
            0x18 => self.trims = self.trims & !0xFFFF | value & 0xFFFF,
            0x3C => self.trims = self.trims & 0xFFFF | value << 16,
            0x1C | 0x20 => self.alarms[(at as usize - 0x1C) / 4] = value,
            0x2C => {
                // Later by parts of a second, or by a whole one less them.
                let steps = f64::from((self.divider & 0x7FFF) + 1);
                let shift = f64::from(value >> 31) - f64::from(value & 0x7FFF) / steps;
                self.since = (now, self.seconds(now) + shift);
            }
            0x44 | 0x48 => self.parts[(at as usize - 0x44) / 4] = value,
            _ => {}
        }
        self.plan(now);
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(c: &mut Calendar, time: u32, date: u32, now: f64) {
        c.feed(32768.0, now);
        c.write(0x24, 0xCA, now);
        c.write(0x24, 0x53, now);
        c.write(0x0C, INIT, now);
        assert_ne!(c.read(0x0C, now) & 1 << 6, 0);
        c.write(0x00, time, now);
        c.write(0x04, date, now);
        c.write(0x0C, 0, now);
    }

    #[test]
    fn a_year_ends() {
        let mut c = Calendar::new();
        // Thursday, the last day of 2026.
        set(&mut c, 0x23_5958, 0x26_9231, 1.0);
        assert_eq!((c.read(0, 2.5), c.read(4, 2.5), c.read(0x28, 2.5)), (0x23_5959, 0x26_9231, 127));
        assert_eq!((c.read(0, 3.0), c.read(4, 3.0)), (0, 0x27_A101));
        // A long year.
        set(&mut c, 0x23_5959, 0x28_4229 & 0xFF_FF3F, 1.0);
        assert_eq!(c.read(4, 2.0) & 0x1F3F, 0x0301);
    }

    #[test]
    fn it_wakes() {
        let mut c = Calendar::new();
        set(&mut c, 0x12_0000, 0x26_9231, 0.0);
        // Every five seconds.
        c.write(0x14, 4, 0.0);
        c.write(0x08, 1 << 14 | 1 << 10 | 4, 0.0);
        assert!((c.next() - 5.0).abs() < 1e-9);
        assert_eq!(c.look(c.next()), 1 << WAKE_LINE);
        assert!((c.next() - 10.0).abs() < 1e-9);
        // An alarm at half past, whatever the hour and the day.
        c.write(0x1C, 1 << 31 | 1 << 23 | 0x3000, 5.0);
        c.write(0x08, 1 << 12 | 1 << 8, 5.0);
        assert!((c.next() - 1800.0).abs() < 1e-6);
        assert_eq!(c.look(c.next()), 1 << ALARM_LINE);
        assert!((c.next() - 5400.0).abs() < 1e-6);
        assert_ne!(c.read(0x0C, 1801.0) & ALARM, 0);
        c.write(0x0C, !ALARM, 1801.0);
        assert_eq!(c.read(0x0C, 1801.0) & ALARM, 0);
    }

    #[test]
    fn days_and_dates_agree() {
        for day in 0..36_525 {
            let (y, m, d) = date_of(day);
            assert_eq!(days_of(y, m, d), day);
        }
    }
}
