//! What each page says of how far off its numbers usually are, from what others measured on real boards
//! (`measured.tsv` of `ecad-bench`).

use crate::theme;
use crate::ui::{Area, Ui, text};
use ecad_bench::trust::{Far, Kind, usual};
use ecad_say::{Said, say};

const STEP: f32 = 16.0;

fn far(by: Far) -> Said {
    match by {
        Far::Percent(by) => say!("{by} %"),
        Far::Times(by) => say!("{by} times"),
        Far::Decibels(by) => say!("{by} dB"),
    }
}

/// How sure numbers of this kind are, in one or two sentences.
pub(crate) fn says(kind: Kind) -> Said {
    let Some(own) = usual(kind) else {
        return match kind {
            Kind::Start => say!("When supplies are up was never compared with a real board."),
            _ => say!("This was never compared with a real board."),
        };
    };
    let (n, middle, worst) = (own.values, far(own.far(own.middle)), far(own.far(own.worst)));
    let first = if own.values < 3 {
        say!("Against {n} value that others measured: up to {worst} off.|Against {n} values that others measured: up to {worst} off.")
    } else {
        say!("Against {n} value that others measured: usually {middle} off, at worst {worst}.|Against {n} values that others measured: usually {middle} off, at worst {worst}.")
    };
    match own.is_mostly_low() {
        Some(true) => first.then(say!("Mostly too low."), " "),
        Some(false) => first.then(say!("Mostly too high."), " "),
        None => first,
    }
}

/// The same, drawn below the numbers it belongs to. `at` has the width of the words.
pub(crate) fn show(ui: &mut Ui, at: Area, y: &mut f32, kind: Kind) {
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), says(kind), STEP, text(theme::SMALL, theme::QUIET)) + 8.0;
}

/// The same with what it is about, where a page has numbers of several kinds.
pub(crate) fn show_named(ui: &mut Ui, at: Area, y: &mut f32, kind: Kind) {
    let name = match kind {
        Kind::Asleep => say!("Currents asleep."),
        Kind::Awake => say!("Currents awake."),
        Kind::Sound => say!("Currents of buzzers."),
        Kind::Motor => say!("Currents of motors."),
        Kind::Loss => say!("Loss."),
        _ => Said::default(),
    };
    let words = name.then(says(kind), " ");
    *y += ui.paragraph(Area::new(at.x, *y, at.w, 1e4), words, STEP, text(theme::SMALL, theme::QUIET)) + 8.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_says_how_far_off_it_is() {
        let own = says(Kind::Warmth).english().to_string();
        assert!(own.starts_with("Against ") && own.contains(" usually ") && own.contains(" %"), "{own}");
        assert!(says(Kind::Lost).english().contains("never compared"));
    }
}
