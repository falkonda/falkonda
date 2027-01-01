//! Single changes that are to stay undone.

use crate::report::{Change, What};
use std::collections::BTreeSet;

/// What an update leaves as it is on the board. Each is the name of a part, for all about it, or that name with one
/// thing after it: `R5 value`, `R5 pad 2`, `R5 field Tolerance`, `R5 add`.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Left(pub BTreeSet<String>);

impl Left {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether this change is among them.
    pub fn has(&self, reference: &str, what: &What) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let Some(own) = what.word() else { return false };
        let one = format!("{reference} {own}");
        // `R5 pad` for all its pads.
        let ends = one.match_indices(' ').map(|(i, _)| i).chain([one.len()]);
        ends.into_iter().any(|end| self.0.contains(one[..end].trim()))
    }

    /// The name of one change here. Tracks have none, as they follow their pads.
    pub fn name_of(change: &Change) -> Option<String> {
        let name = format!("{} {}", change.reference, change.what.word()?);
        Some(name.trim().to_owned())
    }
}

impl What {
    /// What it is about, in a word or two that stay the same from one update to the next.
    pub fn word(&self) -> Option<String> {
        Some(match self {
            What::Added { .. } => "add".into(),
            What::Replaced { .. } => "footprint".into(),
            What::Removed | What::RemovedVariant { .. } => "remove".into(),
            What::Reference { .. } => "name".into(),
            What::Value { .. } => "value".into(),
            What::Field { name, .. } => format!("field {name}"),
            What::Net { pad, .. } => format!("pad {pad}"),
            What::Attribute { name, .. } => format!("mark {name}"),
            What::Classes { .. } => "classes".into(),
            What::Variant { name } | What::VariantGone { name } => format!("variant {name}"),
            What::VariantAttribute { variant, name, .. } => format!("variant {variant} {name}"),
            What::VariantField { variant, name, .. } => format!("variant {variant} {name}"),
            What::VariantSame { variant } => format!("variant {variant}"),
            What::Link { .. } => "link".into(),
            What::Sheet { .. } | What::SheetFile { .. } => "sheet".into(),
            What::Filters { .. } => "filters".into(),
            What::Jumpers => "jumpers".into(),
            What::Units => "units".into(),
            What::Rewired { .. } => return None,
        })
    }
}
