//! What is found about a pair, in plain words, for the window and the command.

use ecad_say::{Said, say, word};
use ecad_board::Layer;
use crate::along::{Along, EXACT};
use crate::glass::{BEARABLE, Weave};

/// Picoseconds, with a second digit only where it says something.
pub fn ps(v: f64) -> Said {
    let v = v.abs();
    Said::measure(if v < 0.95 { format!("{v:.2} ps") } else { format!("{v:.1} ps") })
}

/// The line that is behind: the first one of a pair is the positive one.
pub fn behind(lag: f64) -> Behind {
    if lag > 0.0 { Behind::Minus } else { Behind::Plus }
}

/// One of the two lines of a pair.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Behind {
    Plus,
    Minus,
}

/// Why it is not enough that both lines are equally long at the end.
pub const HARM: &str = word!("Lines that are apart in time send noise, even if both are equally long at the end.");

impl Along {
    /// How much there is to worry about a pair, with what the glass does to it. From 1 on something should be done.
    pub fn worry(&self, glass: &Weave) -> f64 {
        let late: f64 = self.late().iter().map(|l| l[1] - l[0]).sum();
        let own = (self.end.abs() / self.needs.lag).max(if late > 0.0 { self.worst().0.abs() / self.needs.lag } else { 0.0 });
        own.max(glass.part(self.needs.bit).unwrap_or(0.0) / BEARABLE)
    }

    /// One line.
    pub fn head(&self) -> Said {
        let late: f64 = self.late().iter().map(|l| l[1] - l[0]).sum();
        let (worst, _) = self.worst();
        if late > 0.0 {
            match behind(worst) {
                Behind::Plus => say!("the plus line is up to {} behind, for {late:.0} mm", ps(worst)),
                Behind::Minus => say!("the minus line is up to {} behind, for {late:.0} mm", ps(worst)),
            }
        } else if !self.is_even() {
            match behind(self.end) {
                Behind::Plus => say!("the plus line arrives {} late", ps(self.end)),
                Behind::Minus => say!("the minus line arrives {} late", ps(self.end)),
            }
        } else if worst.abs() > self.needs.lag {
            say!("good, up to {} behind but not for long", ps(worst))
        } else {
            say!("good, side by side all the way")
        }
    }

    /// Why that matters, and how much is allowed.
    pub fn why(&self) -> Said {
        let allowed = match self.needs.bit {
            Some(bit) => say!("{} are allowed, at {:.0} ps for a bit", ps(self.needs.lag), bit),
            None => say!("{} are allowed", ps(self.needs.lag)),
        };
        let where_ = self.jumps.iter().max_by(|a, b| a.lag.abs().total_cmp(&b.lag.abs())).filter(|_| !self.is_good());
        match where_ {
            Some(j) => say!("The most of it, {}, comes {}. {allowed}.", ps(j.lag), j.cause.words()),
            None if self.worst().0.abs() < EXACT => say!("Both lines are equally long everywhere. {allowed}."),
            None => say!("At most {} apart, {} at the end. {allowed}.", ps(self.worst().0), ps(self.end)),
        }
    }
}

impl Weave {
    /// `name` says how people call a layer.
    pub fn words(&self, bit: Option<f64>, name: impl Fn(Layer) -> String) -> Said {
        let (usual, worst) = (ps(self.usual), ps(self.worst.max(self.usual)));
        let adds = match self.part(bit) {
            Some(p) => say!("The glass adds up to {usual} on 19 of 20 boards, {:.0} % of a bit, {worst} at worst.", p * 100.0),
            None => say!("The glass adds up to {usual} on 19 of 20 boards, {worst} at worst."),
        };
        let most = self.most.map(|(layer, cloth, straight)| {
            say!("Most of it from the glass {} beside {}, where it runs {straight:.0} mm straight along the threads.", cloth.name, name(layer))
        });
        let help = (!self.is_good(bit)).then(|| say!("A slight zigzag or a turned board helps."));
        most.into_iter().chain(help).fold(adds, |all, next| all.then(next, " "))
    }
}
