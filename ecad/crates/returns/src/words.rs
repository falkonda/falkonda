//! What a way back means, in plain words, for the window and the command.

use crate::back::Back;
use ecad_advice::Trouble;

/// When less than this comes back near the track, that is worth a word, but no warning.
const GOOD: f64 = 0.6;
/// How many times further than usual half of the current has to be for a detour.
const DETOUR: f64 = 3.0;

/// What there is to say about a way back.
#[derive(Clone, PartialEq, Debug)]
pub struct Words {
    /// One line.
    pub head: String,
    /// Why that is so, and what it does.
    pub why: String,
    /// What would help, if something has to.
    pub help: Option<String>,
    /// It does harm. All else is only to be known.
    pub is_flaw: bool,
}

/// In percent, but never 0 for something that is there.
fn percent(part: f64) -> String {
    match part * 100.0 {
        p if p < 1.0 => "less than 1 %".to_owned(),
        p if p < 9.95 => format!("about {p:.1} %"),
        p => format!("about {p:.0} %"),
    }
}

/// What a place throws back, and how much of that the signal bears.
pub fn bears(t: &Trouble) -> String {
    let (part, limit) = (percent(t.part), format!("{:.0} %", 100.0 * t.bearable));
    match t.is_flaw() {
        true => format!("It throws back {part} of the signal, and {limit} is the most it should be."),
        false => format!("It throws back {part} of the signal. Up to {limit} do no harm."),
    }
}

impl Back {
    /// Whether half of the current goes around something.
    pub fn is_far(&self) -> bool {
        self.ways.len() == 1 && self.quick.aside > DETOUR * self.reach
    }

    pub fn words(&self) -> Words {
        if let Some(worst) = self.troubles.iter().find(|t| t.is_flaw()) {
            let others = self.troubles.iter().filter(|t| t.is_flaw()).count() - 1;
            let more = match others {
                0 => String::new(),
                1 => " There is one more such place on its way.".to_owned(),
                n => format!(" There are {n} more such places on its way."),
            };
            let why = format!("{} {}{more}", worst.says, bears(worst));
            return Words { head: worst.title.clone(), why, help: worst.cause.clone(), is_flaw: true };
        }
        let calm = |head: String, why: String| Words { head, why, help: None, is_flaw: false };
        if self.ways.len() == 2 {
            let why = "The two lines of a pair carry the same current in opposite ways, so they are the way back of each other. Keep them side by side all the way.";
            return calm(format!("{:.0} % comes back on the other line", 100.0 * self.quick.near), why.to_owned());
        }
        if self.is_far() {
            let head = format!("Half of it goes {:.0} mm aside, and that is fine here", self.quick.aside);
            let why = match self.troubles.first() {
                Some(t) => format!("The copper below has a gap on its way. {}", bears(t)),
                None => "The copper below does not lead it straight back. This signal is slow enough, or the way short enough, that it does no harm.".to_owned(),
            };
            return calm(head, why);
        }
        if self.quick.near >= GOOD {
            let why = "Signal and way back are close to each other, so the loop is small. A small loop sends little noise and picks up little.";
            return calm("Good: it comes back right below".to_owned(), why.to_owned());
        }
        let why = "The copper below is far away or has holes, so the way back is wider than it could be. This signal bears that. A layer of ground right below the track would hold it together.";
        calm("It spreads beside the track".to_owned(), why.to_owned())
    }

    /// The same for a slow signal.
    pub fn slow_words() -> Words {
        let why = "Slow currents go where the resistance is least, all over the copper. Fast ones stay right below their track, as that makes the smallest magnetic field.";
        Words { head: "A slow signal takes the shortest way".to_owned(), why: why.to_owned(), help: None, is_flaw: false }
    }
}
