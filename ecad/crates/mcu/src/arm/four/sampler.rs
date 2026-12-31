//! The converters of an STM32F4, from voltages to numbers of up to 12 bits.

/// Cycles that it looks at a voltage, by the setting of a channel.
const LOOKS: [u64; 8] = [3, 15, 28, 56, 84, 112, 144, 480];

const DONE: u32 = 1 << 1;
const DONE_FIRST: u32 = 1 << 2;
const BEGAN_FIRST: u32 = 1 << 3;
const BEGAN: u32 = 1 << 4;
/// A number came before the last one was taken.
const LOST: u32 = 1 << 5;

#[derive(Clone, Copy, Debug)]
struct Job {
    channel: u8,
    /// One of those that go before the others.
    is_first: bool,
    place: u32,
    /// When the voltage is taken, and when the number is there.
    taken: u64,
    ends: u64,
    /// Of 12 bits.
    value: Option<u16>,
}

#[derive(Clone, Copy, Debug)]
pub struct Sampler {
    status: u32,
    controls: [u32; 2],
    times: [u32; 2],
    offsets: [u32; 4],
    limits: [u32; 2],
    row: [u32; 3],
    first: u32,
    results: [u16; 4],
    data: u16,
    job: Option<Job>,
    /// Where the row goes on after those that go before.
    goes_on: Option<u32>,
    /// The next one of a row that is done in pieces.
    piece: u32,
    /// A cycle of its clock, in cycles of the processor.
    pub slow: u64,
    /// A number is there that has to be moved away.
    is_new: bool,
    /// The last move of a round is over, and the program wants no more after it.
    is_over: bool,
}

impl Default for Sampler {
    fn default() -> Sampler {
        Sampler {
            status: 0,
            controls: [0; 2],
            times: [0; 2],
            offsets: [0; 4],
            limits: [0xFFF, 0],
            row: [0; 3],
            first: 0,
            results: [0; 4],
            data: 0,
            job: None,
            goes_on: None,
            piece: 0,
            slow: 2,
            is_new: false,
            is_over: false,
        }
    }
}

impl Sampler {
    fn is_on(&self) -> bool {
        self.controls[1] & 1 != 0
    }

    fn one(&self, bit: u32) -> bool {
        self.controls[0] >> bit & 1 != 0
    }

    fn two(&self, bit: u32) -> bool {
        self.controls[1] >> bit & 1 != 0
    }

    fn length(&self) -> u32 {
        if self.one(8) { (self.row[0] >> 20 & 15) + 1 } else { 1 }
    }

    fn first_length(&self) -> u32 {
        if self.one(8) { (self.first >> 20 & 3) + 1 } else { 1 }
    }

    fn channel(&self, place: u32) -> u8 {
        (self.row[2 - (place / 6) as usize] >> (5 * (place % 6)) & 31) as u8
    }

    fn first_channel(&self, place: u32) -> u8 {
        // The last ones of the four places are used if there are fewer.
        let from = 3 - (self.first >> 20 & 3);
        (self.first >> (5 * (from + place)) & 31) as u8
    }

    fn begin(&mut self, channel: u8, is_first: bool, place: u32, now: u64) {
        let k = u32::from(channel);
        let bits = if k < 10 { self.times[1] >> (3 * k) } else { self.times[0] >> (3 * (k - 10)) };
        let taken = now + LOOKS[(bits & 7) as usize] * self.slow;
        // One cycle for each bit.
        let ends = taken + u64::from(12 - 2 * (self.controls[0] >> 24 & 3)) * self.slow;
        self.job = Some(Job { channel, is_first, place, taken, ends, value: None });
    }

    /// Begins with the row of channels.
    pub fn start(&mut self, now: u64) {
        if self.is_on() && self.job.is_none() && self.status & LOST == 0 {
            self.status |= BEGAN;
            let place = if self.one(11) { self.piece % self.length() } else { 0 };
            self.begin(self.channel(place), false, place, now);
        }
    }

    pub fn start_first(&mut self, now: u64) {
        if !self.is_on() || self.job.is_some_and(|j| j.is_first) {
            return;
        }
        if let Some(job) = self.job {
            self.goes_on = Some(job.place);
        }
        self.status |= BEGAN_FIRST;
        self.begin(self.first_channel(0), true, 0, now);
    }

    /// What begins the row from outside, if the program allows it.
    pub fn trigger(&self) -> Option<u32> {
        (self.is_on() && self.controls[1] >> 28 & 3 != 0).then_some(self.controls[1] >> 24 & 15)
    }

    pub fn first_trigger(&self) -> Option<u32> {
        (self.is_on() && self.controls[1] >> 20 & 3 != 0).then_some(self.controls[1] >> 16 & 15)
    }

    pub fn next(&self) -> u64 {
        self.job.map_or(u64::MAX, |j| if j.value.is_none() { j.taken } else { j.ends })
    }

    /// Does what is due. Gives the channel whose voltage it has to know now.
    pub fn look(&mut self, now: u64) -> Option<u8> {
        let job = self.job?;
        let Some(whole) = job.value else {
            return (job.taken <= now).then_some(job.channel);
        };
        if job.ends > now {
            return None;
        }
        self.job = None;
        let less = 2 * (self.controls[0] >> 24 & 3);
        let value = whole >> less;
        self.guard(job, value);
        // On the left, those of six bits stand in the lower half.
        let left = if less == 6 { 2 } else { 4 + less };
        if job.is_first {
            self.end_first(job, value, left);
            return None;
        }
        let is_last = job.place + 1 >= self.length();
        let each = self.two(10);
        // It gets lost if somebody should have taken the one before.
        if self.two(8) && self.is_new || each && self.status & DONE != 0 {
            self.status |= LOST;
            return None;
        }
        self.data = if self.two(11) { value << left } else { value };
        self.is_new = self.two(8) && !self.is_over;
        if is_last || each {
            self.status |= DONE;
        }
        if self.one(11) {
            // A piece of the row for each start.
            self.piece = (job.place + 1) % self.length();
            let long = (self.controls[0] >> 13 & 7) + 1;
            if !is_last && (job.place + 1) % long != 0 {
                self.begin(self.channel(job.place + 1), false, job.place + 1, job.ends);
            }
        } else if !is_last {
            self.begin(self.channel(job.place + 1), false, job.place + 1, job.ends);
        } else if self.one(10) {
            self.start_first(job.ends);
        } else if self.two(1) {
            self.begin(self.channel(0), false, 0, job.ends);
        }
        None
    }

    fn end_first(&mut self, job: Job, value: u16, left: u32) {
        let out = i32::from(value) - self.offsets[job.place as usize & 3] as i32;
        self.results[job.place as usize & 3] = (if self.two(11) { out << (left - 1) } else { out }) as u16;
        if job.place + 1 < self.first_length() {
            return self.begin(self.first_channel(job.place + 1), true, job.place + 1, job.ends);
        }
        self.status |= DONE_FIRST;
        if let Some(place) = self.goes_on.take() {
            self.begin(self.channel(place), false, place, job.ends);
        } else if self.one(10) && self.two(1) {
            self.begin(self.channel(0), false, 0, job.ends);
        }
    }

    /// Says when a voltage leaves its limits.
    fn guard(&mut self, job: Job, value: u16) {
        let listens = self.one(if job.is_first { 22 } else { 23 });
        let is_meant = !self.one(9) || self.controls[0] & 31 == u32::from(job.channel);
        let [high, low] = self.limits;
        if listens && is_meant && !(low..=high).contains(&value.into()) {
            self.status |= 1;
        }
    }

    pub fn give(&mut self, part: f64) {
        if let Some(job) = &mut self.job
            && job.value.is_none()
        {
            job.value = Some((part * 4096.0).clamp(0.0, 4095.0) as u16);
        }
    }

    /// The three bits of the register that shows all converters at once.
    pub fn status(&self) -> u32 {
        self.status
    }

    pub fn read(&mut self, at: u32) -> u32 {
        match at {
            0x00 => self.status,
            0x04 => self.controls[0],
            0x08 => self.controls[1],
            0x0C | 0x10 => self.times[(at as usize - 0x0C) / 4],
            0x14..=0x20 => self.offsets[(at as usize - 0x14) / 4],
            0x24 | 0x28 => self.limits[(at as usize - 0x24) / 4],
            0x2C..=0x34 => self.row[(at as usize - 0x2C) / 4],
            0x38 => self.first,
            0x3C..=0x48 => self.results[(at as usize - 0x3C) / 4].into(),
            0x4C => {
                self.status &= !DONE;
                self.is_new = false;
                self.data.into()
            }
            _ => 0,
        }
    }

    pub fn write(&mut self, at: u32, value: u32, now: u64) {
        match at {
            0x00 => self.status &= value,
            0x04 => {
                self.controls[0] = value & 0x07C0_FFFF;
                self.piece = 0;
            }
            0x08 => {
                // The bits that begin go off by themselves.
                self.controls[1] = value & 0x3F3F_0F03;
                if value & 1 << 8 == 0 {
                    (self.is_new, self.is_over) = (false, false);
                }
                if value & 1 == 0 {
                    (self.job, self.goes_on) = (None, None);
                    return;
                }
                if value & 1 << 22 != 0 {
                    self.start_first(now);
                }
                if value & 1 << 30 != 0 {
                    self.start(now);
                }
            }
            0x0C | 0x10 => self.times[(at as usize - 0x0C) / 4] = value,
            0x14..=0x20 => self.offsets[(at as usize - 0x14) / 4] = value & 0xFFF,
            0x24 | 0x28 => self.limits[(at as usize - 0x24) / 4] = value & 0xFFF,
            0x2C..=0x34 => {
                self.row[(at as usize - 0x2C) / 4] = value;
                self.piece = 0;
            }
            0x38 => self.first = value,
            _ => {}
        }
    }

    pub fn asks(&self) -> bool {
        self.status & DONE != 0 && self.one(5)
            || self.status & DONE_FIRST != 0 && self.one(7)
            || self.status & 1 != 0 && self.one(6)
            || self.status & LOST != 0 && self.one(26)
    }

    /// Whether a number waits to be moved away.
    pub fn transfers(&self) -> bool {
        self.is_new && self.status & LOST == 0
    }

    /// The mover has done a whole round.
    pub fn round_is_over(&mut self) {
        self.is_over = !self.two(9);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Sampler, parts: &[f64]) -> Vec<(u8, u64)> {
        let mut out = Vec::new();
        for part in parts {
            let at = s.next();
            let Some(channel) = s.look(at) else { break };
            s.give(*part);
            out.push((channel, s.next()));
            s.look(s.next());
        }
        out
    }

    #[test]
    fn it_takes_as_long_as_the_sheet_says() {
        let mut s = Sampler { slow: 2, ..Sampler::default() };
        s.write(0x08, 1, 0);
        s.write(0x34, 5, 0);
        s.write(0x08, 1 | 1 << 30, 100);
        // 3 cycles to look and 12 to work, of a clock with half the speed.
        assert_eq!(run(&mut s, &[0.5]), [(5, 130)]);
        assert_eq!((s.read(0), s.read(0x4C), s.read(0)), (BEGAN | DONE, 2048, BEGAN));
        // Eight bits are quicker.
        s.write(0x04, 2 << 24, 0);
        s.write(0x08, 1 | 1 << 30, 200);
        assert_eq!(run(&mut s, &[0.25]), [(5, 222)]);
        assert_eq!(s.read(0x4C), 64);
    }

    #[test]
    fn a_row_gives_one_after_the_other() {
        let mut s = Sampler::default();
        s.write(0x04, 1 << 8, 0);
        s.write(0x2C, 2 << 20, 0);
        s.write(0x34, 1 | 2 << 5 | 17 << 10, 0);
        s.write(0x08, 1 | 1 << 8 | 1 << 30, 0);
        for channel in [1, 2, 17] {
            assert_eq!(run(&mut s, &[0.1])[0].0, channel);
            assert!(s.transfers());
            s.read(0x4C);
        }
        assert_eq!(s.next(), u64::MAX);
        // Nobody takes them.
        s.write(0x08, 1 | 1 << 8 | 1 << 30, 1000);
        run(&mut s, &[0.1, 0.1]);
        assert_ne!(s.read(0) & LOST, 0);
        assert_eq!(s.next(), u64::MAX);
    }
}
