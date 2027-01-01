//! The coil for a wanted inductance.

use crate::{Values, Winding};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wanted {
    pub henries: f64,
    /// Where it is used. The current crowds at the edges of the tracks the more, the faster it changes.
    pub hertz: f64,
}

/// Closer than the factory etches it.
const CLOSE: f64 = 0.002;
/// A size that one can read.
const STEP: f64 = 10_000.0;

impl Winding {
    /// As few turns as it takes, and then made smaller until it is right: less copper, fewer ohms. `self` says how large it
    /// may be. If that is too small, the error is the most that fits.
    pub fn for_inductance(&self, want: &Wanted) -> Result<(Winding, Values), Option<Values>> {
        let most = self.most_turns();
        let with = |turns: f64| Winding { turns, ..*self };
        if most < 1.0 || want.henries.is_nan() || want.henries <= 0.0 {
            return Err(None);
        }
        // The formula is off by about the same part for coils that are alike, so it is set right each time.
        let (mut off, mut best) = (1.0, None);
        let mut turns = most;
        for _ in 0..6 {
            let halves = (2..=(most * 2.0) as usize).map(|h| h as f64 / 2.0);
            turns = halves.clone().find(|t| with(*t).about() * off >= want.henries).unwrap_or(most);
            let v = with(turns).values(want.hertz);
            off = v.henries / with(turns).about();
            let is_enough = v.henries >= want.henries;
            if is_enough {
                best = Some((turns, v));
            }
            let fewer = with(turns - 0.5).about() * off;
            if (is_enough && (turns <= 1.0 || fewer < want.henries)) || (!is_enough && turns >= most) {
                break;
            }
        }
        let Some((turns_now, mut v)) = best else { return Err(Some(with(turns).values(want.hertz))) };
        let mut w = with(turns_now);
        // Its inductance goes about with its size.
        let (mut small, mut large) = (0, w.outer);
        for _ in 0..8 {
            if (v.henries / want.henries - 1.0).abs() < CLOSE {
                break;
            }
            if v.henries > want.henries { large = w.outer } else { small = w.outer }
            let aimed = f64::from(w.outer) * (want.henries / v.henries).powf(0.7);
            let inside = aimed > f64::from(small) && aimed < f64::from(large);
            let next = Winding { outer: if inside { ecad_geom::round(aimed / STEP) * STEP as i32 } else { (small / 2 + large / 2) / STEP as i32 * STEP as i32 }, ..w };
            if !next.fits() {
                break;
            }
            (w, v) = (next, next.values(want.hertz));
        }
        Ok((w, v))
    }
}
