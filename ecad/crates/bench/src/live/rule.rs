//! Logic chips told by formulas, for those that fit none of the usual kinds. How a formula is written
//! stands in `ecad_spice::Rule`, which circuits have too.

use super::logic::{Out, Pin, Unit};
pub use ecad_spice::Rule;

/// A unit out of a rule. It lives as long as the program, as the table does.
pub(super) fn unit<'a>(words: impl Iterator<Item = &'a str>, is_steady: bool) -> Option<Unit> {
    let words: Vec<&str> = words.collect();
    let (rule, inputs, outputs) = Rule::read(words.iter().copied())?;
    let does = super::logic::Does::Rule(Box::leak(Box::new((rule, words.join(" ")))));
    let inputs = inputs.into_iter().map(Pin::Number).collect();
    let outputs = outputs.into_iter().map(|n| Out::Pin(Pin::Number(n))).collect();
    Some(Unit { does, inputs, outputs, is_steady, is_open: false })
}
