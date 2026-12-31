//! What is found about a pair, in plain words, for the window and the command.

use ecad_board::Layer;
use crate::along::{Along, EXACT};
use crate::glass::{BEARABLE, Weave};

/// Picoseconds, with a second digit only where it says something.
pub fn ps(v: f64) -> String {
    let v = v.abs();
    if v < 0.95 { format!("{v:.2} ps") } else { format!("{v:.1} ps") }
}

/// The line that is behind: the first one of a pair is the positive one.
pub fn behind(lag: f64) -> &'static str {
    if lag > 0.0 { "minus" } else { "plus" }
}

/// Why it is not enough that both lines are equally long at the end.
pub const HARM: &str = "Lines that are apart in time send noise, even if both are equally long at the end.";

impl Along {
    /// How much there is to worry about a pair, with what the glass does to it. From 1 on something should be done.
    pub fn worry(&self, glass: &Weave) -> f64 {
        let late: f64 = self.late().iter().map(|l| l[1] - l[0]).sum();
        let own = (self.end.abs() / self.needs.lag).max(if late > 0.0 { self.worst().0.abs() / self.needs.lag } else { 0.0 });
        own.max(glass.part(self.needs.bit).unwrap_or(0.0) / BEARABLE)
    }

    /// One line.
    pub fn head(&self) -> String {
        let late: f64 = self.late().iter().map(|l| l[1] - l[0]).sum();
        let (worst, _) = self.worst();
        if late > 0.0 {
            format!("the {} line is up to {} behind, for {late:.0} mm", behind(worst), ps(worst))
        } else if !self.is_even() {
            format!("the {} line arrives {} late", behind(self.end), ps(self.end))
        } else if worst.abs() > self.needs.lag {
            format!("good, up to {} behind but not for long", ps(worst))
        } else {
            "good, side by side all the way".to_owned()
        }
    }

    /// Why that matters, and how much is allowed.
    pub fn why(&self) -> String {
        let allowed = match self.needs.bit {
            Some(bit) => format!("{} are allowed, at {:.0} ps for a bit", ps(self.needs.lag), bit),
            None => format!("{} are allowed", ps(self.needs.lag)),
        };
        let where_ = self.jumps.iter().max_by(|a, b| a.lag.abs().total_cmp(&b.lag.abs())).filter(|_| !self.is_good());
        match where_ {
            Some(j) => format!("The most of it, {}, comes {}. {allowed}.", ps(j.lag), j.cause.words()),
            None if self.worst().0.abs() < EXACT => format!("Both lines are equally long everywhere. {allowed}."),
            None => format!("At most {} apart, {} at the end. {allowed}.", ps(self.worst().0), ps(self.end)),
        }
    }
}

impl Weave {
    /// `name` says how people call a layer.
    pub fn words(&self, bit: Option<f64>, name: impl Fn(Layer) -> String) -> String {
        let part = self.part(bit).map_or(String::new(), |p| format!(", {:.0} % of a bit", p * 100.0));
        let most = self.most.map_or(String::new(), |(layer, cloth, straight)| {
            format!(" Most of it from the glass {} beside {}, where it runs {straight:.0} mm straight along the threads.", cloth.name, name(layer))
        });
        let help = if self.is_good(bit) { "" } else { " A slight zigzag or a turned board helps." };
        format!("The glass adds up to {} on 19 of 20 boards{part}, {} at worst.{most}{help}", ps(self.usual), ps(self.worst.max(self.usual)))
    }
}
