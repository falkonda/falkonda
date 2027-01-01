//! What to tell people about circuits that were laid out like others.

use ecad_say::{Said, say};
use crate::{Fresh, Place};

/// `CH2`, `CH2 and CH3`, `CH2, CH3 and 6 more`.
pub fn listed(all: &[String]) -> Said {
    match all {
        [] => Said::default(),
        [one] => Said::name(one.clone()),
        [most @ .., last] if all.len() <= 4 => say!("{} and {last}", most.join(", ")),
        [a, b, rest @ ..] => say!("{a}, {b} and {} more", rest.len()),
    }
}

/// What an update laid out by itself, in one sentence for each finished circuit. Empty if there was nothing.
pub fn told(fresh: &[Fresh]) -> Said {
    let mut groups: Vec<((&str, bool, bool), Vec<&Fresh>)> = Vec::new();
    for f in fresh {
        let key = (f.like.as_str(), f.is_kept, f.is_worked_out);
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(f),
            None => groups.push((key, vec![f])),
        }
    }
    let one = |((like, is_kept, is_worked_out), all): &((&str, bool, bool), Vec<&Fresh>)| {
        let names: Vec<String> = all.iter().map(|f| f.name.clone()).collect();
        let like = match is_kept {
            true if *is_worked_out => say!("as its chip needs it"),
            true => say!("as it was kept with the block"),
            false => say!("like {like}"),
        };
        let beside = all.iter().filter(|f| f.place == Place::Beside).count();
        let what = match all.len() {
            1 => say!("{} is laid out {like}", listed(&names)),
            _ => say!("{} are laid out {like}", listed(&names)),
        };
        match beside {
            0 => what,
            n if n == all.len() => say!("{what}, beside the board"),
            _ => say!("{what}, some beside the board as there is no more room"),
        }
    };
    Said::join(groups.iter().map(one), ". ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_laid_out_is_told_in_one_sentence() {
        let fresh = |name: &str, like: &str, is_kept, place| Fresh {
            name: name.into(),
            like: like.into(),
            is_kept,
            is_worked_out: false,
            place,
            parts: Vec::new(),
            others: Vec::new(),
            open: Vec::new(),
        };
        assert_eq!(told(&[]), "");
        let row = [fresh("CH2", "CH1", false, Place::InLine), fresh("CH3", "CH1", false, Place::InLine)];
        assert_eq!(told(&row), "CH2 and CH3 are laid out like CH1");
        let kept = [fresh("Amp", "amp", true, Place::Beside), row[0].clone()];
        assert_eq!(told(&kept), "Amp is laid out as it was kept with the block, beside the board. CH2 is laid out like CH1");
        let many: Vec<String> = (1..=8).map(|n| format!("CH{n}")).collect();
        assert_eq!(listed(&many), "CH1, CH2 and 6 more");
        assert_eq!(listed(&many[..4]), "CH1, CH2, CH3 and CH4");
    }
}
