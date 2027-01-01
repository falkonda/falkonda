//! What a command takes, for that one alone, and what was meant by one that is not there.

use crate::HELP;
use std::process::ExitCode;

fn names() -> Vec<&'static str> {
    let mut all: Vec<&str> = HELP.lines().filter_map(|l| l.strip_prefix("  ecad ")?.split(' ').next()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The part of the help about one command.
pub fn of(name: &str) -> Option<String> {
    let mut is_in = false;
    let lines = HELP.lines().skip(2).filter(|l| {
        if let Some(rest) = l.strip_prefix("  ecad ") {
            is_in = rest.split(' ').next() == Some(name);
        }
        is_in
    });
    let text = lines.fold(String::new(), |all, l| all + l + "\n");
    (!text.is_empty()).then_some(text)
}

/// How many letters are missing, too many, other or swapped.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().take(40).collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<_>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let other = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = other.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(rows[i - 2][j - 2] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

fn meant(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    let near = names().into_iter().map(|n| (apart(&name, n), n)).min()?;
    (near.0 <= 2 && near.0 < near.1.len().min(name.chars().count())).then_some(near.1)
}

/// For words that no command takes.
pub fn wrong(args: &[&str]) -> ExitCode {
    let Some(&name) = args.first() else { return ExitCode::from(2) };
    if let Some(takes) = of(name) {
        eprint!("`ecad {name}` can't be used like this. It takes:\n\n{takes}");
    } else {
        eprintln!("there is no command `{name}`");
        match meant(name) {
            Some(near) => eprintln!("Did you mean `ecad {near}`?"),
            None if std::path::Path::new(name).is_file() => eprintln!("To see this file: `ecad show {name}`"),
            None => {}
        }
        eprintln!("`ecad help` lists all commands, and `ecad help COMMAND` what one of them takes");
    }
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_has_a_help_of_its_own() {
        let all = names();
        assert!(all.len() > 90, "{}", all.len());
        for name in all {
            let text = of(name).unwrap();
            assert!(text.starts_with(&format!("  ecad {name}")) && text.len() < HELP.len() / 5, "{name}: {text}");
        }
        assert!(of("fil").is_none() && of("").is_none());
    }

    #[test]
    fn a_slip_of_the_fingers_is_understood() {
        for (typed, near) in [("flil", "fill"), ("DRC", "drc"), ("rout", "route"), ("simulat", "simulate"), ("teardrop", "teardrops")] {
            assert_eq!(meant(typed), Some(near), "{typed}");
        }
        for typed in ["", "x", "qq", "blinker.kicad_pcb", "öäü"] {
            assert_eq!(meant(typed), None, "{typed}");
        }
    }
}
