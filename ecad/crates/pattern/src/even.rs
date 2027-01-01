//! How even a pattern is, in numbers: the distances between neighbours, and the light on a wall.

use ecad_geom::Vec2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Even {
    /// The least and the greatest distance from a part to the one next to it, in millimetres.
    pub next: [f64; 2],
}

/// From each place to the nearest other one.
pub fn nearest(all: &[Vec2]) -> Vec<f64> {
    let one = |i: usize| {
        let others = all.iter().enumerate().filter(|(k, _)| *k != i);
        others.map(|(_, p)| (*p - all[i]).length()).fold(f64::INFINITY, f64::min)
    };
    (0..all.len()).map(one).collect()
}

impl Even {
    pub fn of(all: &[Vec2]) -> Even {
        let near = nearest(all);
        let least = near.iter().copied().fold(f64::INFINITY, f64::min);
        Even { next: [least, near.iter().copied().fold(0.0, f64::max)] }
    }
}

/// An LED as its data sheet has it: at so many degrees from straight ahead it gives half of its light. Most white ones
/// without a lens have 60.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Beam(pub f64);

impl Default for Beam {
    fn default() -> Beam {
        Beam(60.0)
    }
}

impl Beam {
    /// The light on a wall that stands in front of the board, compared with one LED one millimetre away. The light of an
    /// LED falls with a power of the cosine (Lambert for 60 degrees), and once more as it meets the wall aslant.
    pub fn light(self, all: &[Vec2], at: Vec2, away: f64) -> f64 {
        let half = self.0.clamp(1.0, 85.0).to_radians();
        let power = 0.5f64.ln() / half.cos().ln();
        let one = |p: &Vec2| {
            let sq = (*p - at).dot(*p - at) + away * away;
            (away / sq.sqrt()).powf(power + 1.0) / sq
        };
        all.iter().map(one).sum()
    }

    /// How much darker it is between two neighbours than right in front of them, at the worst place: 0 is even, 1 is
    /// dark. That is what the eye sees as dots.
    pub fn dots(self, all: &[Vec2], away: f64) -> f64 {
        let near = nearest(all);
        let mut worst: f64 = 0.0;
        for i in 0..all.len() {
            for k in i + 1..all.len() {
                // Neighbours, and not those behind them.
                if (all[i] - all[k]).length() > 1.2 * near[i].max(near[k]) {
                    continue;
                }
                let middle = (all[i] + all[k]).scaled(0.5);
                let ahead = (self.light(all, all[i], away) + self.light(all, all[k], away)) / 2.0;
                worst = worst.max(1.0 - self.light(all, middle, away) / ahead);
            }
        }
        worst
    }

    /// From this many millimetres on, a diffuser in front of the board shows no dots: between two LEDs it is less than
    /// `least` darker than in front of them.
    pub fn smooth_from(self, all: &[Vec2], least: f64) -> f64 {
        let (mut low, mut high) = (0.1, 1.0);
        while self.dots(all, high) > least && high < 10_000.0 {
            (low, high) = (high, high * 1.5);
        }
        for _ in 0..30 {
            let middle = (low + high) / 2.0;
            if self.dots(all, middle) > least { low = middle } else { high = middle }
        }
        high
    }

    /// The darkest place on the wall compared with the brightest, among those that lie in front of the parts and
    /// between them.
    pub fn spread(self, all: &[Vec2], away: f64) -> f64 {
        let hull = hull(all);
        let low = |f: fn(&Vec2) -> f64| all.iter().map(f).fold(f64::INFINITY, f64::min);
        let high = |f: fn(&Vec2) -> f64| all.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        let (x, y) = ([low(|p| p.x), high(|p| p.x)], [low(|p| p.y), high(|p| p.y)]);
        let (mut least, mut most) = (f64::INFINITY, 0.0f64);
        let mut see = |at: Vec2| {
            let l = self.light(all, at, away);
            (least, most) = (least.min(l), most.max(l));
        };
        all.iter().for_each(|&p| see(p));
        const STEPS: usize = 40;
        for i in 0..=STEPS {
            for k in 0..=STEPS {
                let part = |r: [f64; 2], n: usize| r[0] + (r[1] - r[0]) * n as f64 / STEPS as f64;
                let at = Vec2::new(part(x, i), part(y, k));
                if is_in(&hull, at) {
                    see(at);
                }
            }
        }
        least / most
    }
}

/// The corners of the smallest shape without dents around some points.
fn hull(all: &[Vec2]) -> Vec<Vec2> {
    let mut sorted = all.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = &Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for &p in points {
            while out.len() >= 2 && (out[out.len() - 1] - out[out.len() - 2]).cross(p - out[out.len() - 1]) <= 1e-9 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut sorted.iter());
    out.extend(half(&mut sorted.iter().rev()));
    out
}

fn is_in(hull: &[Vec2], p: Vec2) -> bool {
    hull.len() >= 3 && (0..hull.len()).all(|i| (hull[(i + 1) % hull.len()] - hull[i]).cross(p - hull[i]) >= -1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(n: i32, pitch: f64) -> Vec<Vec2> {
        (0..n * n).map(|i| Vec2::new(f64::from(i % n) * pitch, f64::from(i / n) * pitch)).collect()
    }

    #[test]
    fn light_of_one_led_is_that_of_lambert() {
        // At 45 degrees: the cosine to the fourth, over the square of the distance.
        let one = [Vec2::new(0.0, 0.0)];
        let (ahead, aside) = (Beam::default().light(&one, one[0], 10.0), Beam::default().light(&one, Vec2::new(10.0, 0.0), 10.0));
        assert!((ahead - 0.01).abs() < 1e-12, "{ahead}");
        assert!((aside / ahead - 0.25).abs() < 1e-9, "{}", aside / ahead);
    }

    #[test]
    fn two_leds_melt_into_one_where_a_sum_by_hand_says_so() {
        // Moreno 2006: two lights of the order m are flattest between them at d = z * sqrt(4 / (m + 3)). For m = 1 that
        // is where the wall is as far away as they are from each other.
        let two = [Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0)];
        let b = Beam::default();
        assert_eq!(b.dots(&two, 10.0), 0.0);
        assert!(b.dots(&two, 5.0) > 0.0);
        // A little nearer than that it is flat enough for the eye.
        let smooth = b.smooth_from(&two, 0.1);
        assert!((5.0..10.0).contains(&smooth), "{smooth}");
    }

    #[test]
    fn close_dots_melt_sooner_than_far_ones() {
        let b = Beam::default();
        let (fine, coarse) = (b.smooth_from(&grid(5, 10.0), 0.1), b.smooth_from(&grid(5, 20.0), 0.1));
        assert!((coarse / fine - 2.0).abs() < 0.05, "{fine} {coarse}");
        assert!(b.spread(&grid(5, 10.0), 10.0) < 1.0);
    }
}
