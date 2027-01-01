//! Values over time, as an instrument or a simulation gives them.

use ecad_say::Said;

/// When each value was taken.
#[derive(Clone, PartialEq, Debug)]
pub enum Times {
    /// In even steps, in seconds.
    Even { start: f64, step: f64 },
    At(Vec<f64>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Curve {
    pub times: Times,
    pub values: Vec<f32>,
    /// Each value holds until the next one, as with a logic analyser. Otherwise the way between two is straight.
    pub holds: bool,
}

/// What the values count.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Volts,
    Amperes,
    /// Only high and low.
    Logic,
    /// Nobody said what a value of one means, as in a file of sound.
    Unknown,
}

/// One input of an instrument.
#[derive(Clone, PartialEq, Debug)]
pub struct Channel {
    pub name: String,
    pub unit: Unit,
    pub curve: Curve,
}

/// What a file of an instrument holds.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Measured {
    /// Who wrote it: `Rigol`, `sigrok`.
    pub from: Said,
    pub channels: Vec<Channel>,
    /// What was not as it should be, in words.
    pub remarks: Vec<Said>,
}

impl Measured {
    pub fn channel(&self, name: &str) -> Option<usize> {
        let same = |c: &Channel| c.name.eq_ignore_ascii_case(name.trim());
        self.channels.iter().position(same)
    }

    /// From when to when, over all channels.
    pub fn span(&self) -> (f64, f64) {
        let all = self.channels.iter().map(|c| c.curve.span());
        all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap_or_default()
    }
}

impl Curve {
    /// Straight lines between points.
    pub fn of(times: Vec<f64>, values: &[f64]) -> Curve {
        Curve { times: Times::At(times), values: values.iter().map(|v| *v as f32).collect(), holds: false }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn time(&self, i: usize) -> f64 {
        match &self.times {
            Times::Even { start, step } => start + step * i as f64,
            Times::At(all) => all[i],
        }
    }

    pub fn span(&self) -> (f64, f64) {
        if self.is_empty() { (0.0, 0.0) } else { (self.time(0), self.time(self.len() - 1)) }
    }

    /// The last value that isn't after this time.
    pub fn before(&self, t: f64) -> usize {
        let after = match &self.times {
            Times::Even { start, step } => ((t - start) / step).floor().clamp(-1.0, self.len() as f64) as isize + 1,
            Times::At(all) => all.partition_point(|x| *x <= t) as isize,
        };
        (after - 1).clamp(0, self.len() as isize - 1) as usize
    }

    /// The value at a time. Beyond the ends that at the end.
    pub fn at(&self, t: f64) -> f64 {
        self.from(self.before(t), t)
    }

    /// The same, if the place before that time is known.
    fn from(&self, i: usize, t: f64) -> f64 {
        let a = f64::from(self.values[i]);
        let (from, Some(b)) = (self.time(i), self.values.get(i + 1)) else { return a };
        if self.holds || t <= from {
            return a;
        }
        let to = self.time(i + 1);
        if to <= from { f64::from(*b) } else { a + (f64::from(*b) - a) * ((t - from) / (to - from)).min(1.0) }
    }

    /// The mean of each of so many pieces of time, which is all that a coarser look can know.
    pub fn means(&self, from: f64, step: f64, count: usize) -> Vec<f64> {
        let mut out = Vec::with_capacity(count);
        let mut i = self.before(from);
        // What the piece up to a time holds, from the point at `i` on.
        let part = |i: usize, t: f64| {
            let a = f64::from(self.values[i]);
            let long = t - self.time(i);
            if long <= 0.0 { a * long } else { (a + self.from(i, t)) / 2.0 * long }
        };
        for k in 0..count {
            let (a, b) = (from + step * k as f64, from + step * (k + 1) as f64);
            let mut sum = -part(i, a);
            while i + 1 < self.len() && self.time(i + 1) <= b {
                let long = self.time(i + 1) - self.time(i);
                let v = f64::from(self.values[i]);
                sum += if self.holds { v * long } else { (v + f64::from(self.values[i + 1])) / 2.0 * long };
                i += 1;
            }
            out.push((sum + part(i, b)) / step);
        }
        out
    }

    /// Between two times, with one point beyond each if there is one.
    pub fn cut(&self, from: f64, to: f64) -> Curve {
        if self.is_empty() {
            return self.clone();
        }
        let (a, b) = (self.before(from), (self.before(to) + 2).min(self.len()));
        let times = match &self.times {
            Times::Even { start, step } => Times::Even { start: start + step * a as f64, step: *step },
            Times::At(all) => Times::At(all[a..b].to_vec()),
        };
        Curve { times, values: self.values[a..b].to_vec(), holds: self.holds }
    }

    /// With another beginning and pace: what was at `t` is at `shift + t * pace`.
    pub fn moved(&self, shift: f64, pace: f64) -> Curve {
        let times = match &self.times {
            Times::Even { start, step } => Times::Even { start: shift + start * pace, step: step * pace },
            Times::At(all) => Times::At(all.iter().map(|t| shift + t * pace).collect()),
        };
        Curve { times, ..self.clone() }
    }

    /// With each value times `gain` and `add` on top.
    pub fn scaled(&self, gain: f64, add: f64) -> Curve {
        let values = self.values.iter().map(|v| (f64::from(*v) * gain + add) as f32).collect();
        Curve { values, times: self.times.clone(), holds: self.holds }
    }

    /// The points for a picture so many points wide: of each column the least and the most.
    pub fn drawn(&self, from: f64, to: f64, wide: usize) -> Vec<[f64; 2]> {
        let part = self.cut(from, to);
        let mut out: Vec<[f64; 2]> = Vec::new();
        let put = |out: &mut Vec<[f64; 2]>, t: f64, v: f64| {
            if let (true, Some(last)) = (part.holds, out.last().copied()) {
                out.push([t, last[1]]);
            }
            out.push([t, v]);
        };
        if part.len() <= 4 * wide {
            (0..part.len()).for_each(|i| put(&mut out, part.time(i), f64::from(part.values[i])));
        } else {
            for all in 0..wide {
                let (a, b) = (all * part.len() / wide, (all + 1) * part.len() / wide);
                let piece = &part.values[a..b];
                let pick = |is_more: fn(f32, f32) -> bool| {
                    (0..piece.len()).fold(0, |best, i| if is_more(piece[i], piece[best]) { i } else { best })
                };
                let (low, high) = (pick(|a, b| a < b), pick(|a, b| a > b));
                let (first, last) = (low.min(high), low.max(high));
                put(&mut out, part.time(a + first), f64::from(piece[first]));
                if last != first {
                    put(&mut out, part.time(a + last), f64::from(piece[last]));
                }
            }
        }
        if let (true, Some(last)) = (part.holds, out.last().copied())
            && last[0] < to.min(self.span().1)
        {
            out.push([to.min(self.span().1), last[1]]);
        }
        out
    }
}
