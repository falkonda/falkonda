//! Coils of tracks, as footprints: for NFC, charging without a cable, sensors and motors.
//!
//! What a coil has is calculated from the drawn copper by `ecad-fields`. A formula only finds where to start.

mod draw;
mod find;
mod put;

pub use find::Wanted;
pub use put::add;

use ecad_geom::Nm;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Form {
    #[default]
    Round,
    Square,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Winding {
    pub form: Form,
    /// From edge to edge of the copper.
    pub outer: Nm,
    /// Turns on each side, in steps of one half.
    pub turns: f64,
    pub width: Nm,
    pub gap: Nm,
    /// Goes on in the same direction on the back.
    pub both: bool,
    /// From the copper of the front to that of the back.
    pub height: Nm,
    /// Of the copper.
    pub thickness: Nm,
}

impl Default for Winding {
    fn default() -> Self {
        Winding { form: Form::Round, outer: 20_000_000, turns: 8.0, width: 200_000, gap: 200_000, both: false, height: 1_550_000, thickness: 35_000 }
    }
}

/// What a coil has, at a frequency.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Values {
    pub henries: f64,
    pub ohms: f64,
    /// Of its copper from end to end, in mm.
    pub length: f64,
}

/// The pad in the middle, and that between both sides.
const VIA: Nm = 600_000;
const DRILL: Nm = 300_000;

impl Winding {
    /// With the copper of this board, and the distance between its sides.
    pub fn on(self, board: &ecad_board::Board) -> Winding {
        let stack = ecad_shape::Stack::new(board);
        let copper = stack.levels.iter().find(|l| l.layer == Some(ecad_board::Layer::F_CU)).map_or(self.thickness, |l| l.thickness);
        let all: Nm = stack.levels.iter().map(|l| l.thickness).sum();
        Winding { thickness: copper.clamp(5_000, 1_000_000), height: (all - copper).clamp(50_000, 10_000_000), ..self }
    }

    /// How many halves of a turn there are on one side.
    fn halves(&self) -> usize {
        (self.turns * 2.0).round().clamp(0.0, 2000.0) as usize
    }

    /// From one turn to the next.
    fn pitch(&self) -> f64 {
        f64::from(self.width) + f64::from(self.gap)
    }

    /// Where the middle of the track crosses the line through the middle of the coil, left and right by turns.
    fn crossing(&self, i: usize) -> f64 {
        let reach = (f64::from(self.outer) - f64::from(self.width)) / 2.0;
        let sign = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
        sign * (reach - i as f64 * self.pitch() / 2.0)
    }

    fn via(&self) -> Nm {
        VIA.max(self.width.min(1_200_000))
    }

    /// The most turns on each side. The pad in the middle has to have its gap, too.
    pub fn most_turns(&self) -> f64 {
        let reach = (f64::from(self.outer) - f64::from(self.width)) / 2.0;
        let pad = f64::from(self.via());
        // From the last crossing the pad goes inwards, and opposite of it is the turn before.
        let least = (pad + f64::from(self.gap)) / 2.0 + self.pitch() / 4.0;
        (((reach - least) / (self.pitch() / 2.0)).floor() / 2.0).max(0.0)
    }

    pub fn fits(&self) -> bool {
        self.width >= 50_000 && self.gap >= 50_000 && self.outer <= 1_000_000_000 && self.halves() >= 2 && self.turns <= self.most_turns() + 1e-9
    }

    /// The free space in the middle.
    pub fn inner(&self) -> Nm {
        let last = self.crossing(self.halves()).abs() * 2.0 - f64::from(self.width);
        ecad_geom::round(last.max(0.0))
    }

    /// Calculated from the copper as it is drawn.
    pub fn values(&self, hertz: f64) -> Values {
        let coil = self.as_field();
        let z = coil.impedance(hertz);
        let henries = z.im / (2.0 * std::f64::consts::PI * hertz);
        Values { henries, ohms: z.re, length: coil.length() }
    }

    /// By the formula of Mohan and others (1999) for the field of a sheet of current. within 8 % for one side,
    /// and far off for two.
    pub fn about(&self) -> f64 {
        let [outer, inner] = [f64::from(self.outer), f64::from(self.inner())].map(|v| v * 1e-9);
        let turns = self.halves() as f64 / 2.0;
        let (mean, full) = ((outer + inner) / 2.0, ((outer - inner) / (outer + inner)).max(1e-3));
        let [a, b, c, d] = match self.form {
            Form::Round => [1.0, 2.46, 0.0, 0.2],
            Form::Square => [1.27, 2.07, 0.18, 0.13],
        };
        let one = 4e-7 * std::f64::consts::PI * turns * turns * mean * a / 2.0 * ((b / full).ln() + c * full + d * full * full);
        if self.both { one * 3.5 } else { one }
    }
}
