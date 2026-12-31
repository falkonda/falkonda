//! From when on two numbers are different.

/// Two numbers are only different if they are further apart than both of these.
///
/// Copper and heat are worked out on small squares that lie otherwise as soon as a track moves by a hair, and times are
/// read between steps. The test `where_a_board_lies_changes_nothing` and the numbers in the note
/// `compare-and-merge` say how much that makes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Least {
    /// In the unit of the number.
    pub by: f64,
    /// As a part of the larger one.
    pub share: f64,
}

impl Least {
    pub const VOLTS: Least = Least { by: 2e-3, share: 0.003 };
    pub const AMPS: Least = Least { by: 1e-4, share: 0.02 };
    pub const WATTS: Least = Least { by: 1e-3, share: 0.02 };
    /// Lost in copper, which goes by the squares.
    pub const LOST: Least = Least { by: 2e-3, share: 0.1 };
    pub const SECONDS: Least = Least { by: 2e-5, share: 0.03 };
    /// The most that a supply jumps to, and the least that it falls to.
    pub const PEAK: Least = Least { by: 2e-2, share: 0.01 };
    pub const RUSH: Least = Least { by: 1e-2, share: 0.05 };
    /// This, and so much of what a part is warmer than the air.
    pub const CELSIUS: Least = Least { by: 1.0, share: 0.03 };
    /// How often something swings, which is counted, and how bright a light is.
    pub const HERTZ: Least = Least { by: 0.0, share: 0.02 };
    pub const LIGHT: Least = Least { by: 1e-5, share: 0.05 };
    pub const NOISE: Least = Least { by: 2e-3, share: 0.1 };
    pub const EYE: Least = Least { by: 5e-3, share: 0.03 };
    /// How far an edge goes past its end, as a part of the step.
    pub const OVER: Least = Least { by: 0.03, share: 0.0 };

    /// How many times too far apart two numbers are to be the same. From 1 on they are different.
    pub fn times(self, a: f64, b: f64) -> f64 {
        (a - b).abs() / self.by.max(self.share * a.abs().max(b.abs()))
    }
}
