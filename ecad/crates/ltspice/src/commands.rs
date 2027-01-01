//! Texts with commands for the simulation, as ours and that of KiCad read them.

use ecad_say::word;
use crate::library::{INCLUDES, command};
use crate::model::Models;
use crate::text;
use ecad_import::Level;

/// What to do with a text on a page.
pub struct Said {
    pub text: String,
    /// Whether the simulation should read it.
    pub is_command: bool,
}

/// Rewrites commands. `None` if nothing is left of them.
pub fn convert(content: &str, models: &mut Models) -> Said {
    let mut out: Vec<String> = Vec::new();
    for line in text::micro(content).lines() {
        let line = line.trim_end();
        if let Some(rest) = command(line, &INCLUDES) {
            match models.libraries.include(rest, models.files, models.report) {
                Some(line) => out.push(line),
                None => {
                    // The parts that need it say so themselves.
                    let text = word!("Files with models that are not beside the schematic. The commands for them are switched off with a * in front");
                    models.report.item(Level::Changed, text, rest);
                    out.push(format!("* {line}"));
                }
            }
        } else if let Some(rest) = command(line, &["tran"]) {
            out.push(transient(rest, models));
        } else if let Some(rest) = command(line, &["params"]) {
            out.push(format!(".param {rest}"));
        } else if let Some(rest) = command(line, &["param"]).filter(|r| !r.contains('=')) {
            out.push(match rest.split_once(char::is_whitespace) {
                Some((name, value)) => format!(".param {name}={}", value.trim()),
                None => line.to_owned(),
            });
        } else if let Some(rest) = command(line, &["step"]) {
            let text = word!("Values that change step by step (.step) stay as a text, and the simulation takes the first one. Several values for a part are set in the panel there, or with --step");
            models.report.item(Level::Changed, text, line);
            out.push(format!("* {line}"));
            if let Some((name, value)) = first_step(rest).filter(|(n, _)| models.params.insert(n.to_lowercase())) {
                out.push(format!(".param {name}={value}"));
            }
        } else if command(line, &["backanno", "wave", "net", "ferret", "savebias", "loadbias", "machine", "endmachine", "state", "rule", "output", "text"]).is_some() {
            let text = word!("Commands that only LTspice has. They are switched off with a * in front");
            models.report.item(Level::Lost, text, line);
            out.push(format!("* {line}"));
        } else if let Some(pairs) = pairs(line) {
            out.extend(pairs);
        } else {
            out.push(line.to_owned());
        }
    }
    Said { text: out.join("\n"), is_command: true }
}

/// The parameter of `.step oct param X 1 10 2` or `.step param X list 1 2 3`, and its first value.
fn first_step(rest: &str) -> Option<(String, String)> {
    let mut words = split(rest.split(';').next()?).into_iter();
    let is = |w: &str, all: &[&str]| all.iter().any(|a| a.eq_ignore_ascii_case(w));
    words.find(|w| !is(w, &["oct", "dec", "lin"])).filter(|w| is(w, &["param"]))?;
    let name = words.next()?;
    let value = words.find(|w| !is(w, &["list"]))?;
    Some((name, value))
}

/// The parameters that a text gives values to, in small letters.
pub fn params(content: &str) -> Vec<String> {
    let lines = content.lines().filter_map(|l| command(l, &["param", "params"]));
    let names = lines.flat_map(|rest| {
        let first = rest.split(|c: char| c.is_whitespace() || c == '=').next().unwrap_or_default();
        let before = rest.match_indices('=').filter_map(|(at, _)| rest[..at].trim_end().rsplit(|c: char| c.is_whitespace() || c == ',').next());
        before.chain([first]).map(str::to_lowercase).collect::<Vec<_>>()
    });
    names.collect()
}

/// `K1 L1 L2 L3 1`, coils on one core, as a line for each two of them, which is all that others read.
fn pairs(line: &str) -> Option<Vec<String>> {
    let words = split(line);
    let (name, factor) = (words.first()?, words.last()?);
    let is = |w: &str, letter: &str| w.get(..1).is_some_and(|c| c.eq_ignore_ascii_case(letter));
    let coils = &words[1..(words.len() - 1).max(1)];
    if !is(name, "k") || coils.len() < 3 || !coils.iter().all(|c| is(c, "l")) {
        return None;
    }
    let all = coils.iter().enumerate().flat_map(|(i, a)| coils[i + 1..].iter().map(move |b| (a, b)));
    let line = |(i, (a, b)): (usize, (&String, &String))| match i {
        0 => format!("{name} {a} {b} {factor}"),
        _ => format!("{name}_{} {a} {b} {factor}", i + 1),
    };
    Some(all.enumerate().map(line).collect())
}

/// `.tran` in the way that all programs read: with a step, and nothing but `uic` behind the times.
fn transient(rest: &str, models: &mut Models) -> String {
    let mut words = split(rest);
    let first_word = words.iter().position(|w| w.starts_with(char::is_alphabetic));
    let options = words.split_off(first_word.unwrap_or(words.len()));
    let mut more = "";
    for o in &options {
        if o.eq_ignore_ascii_case("uic") {
            more = " uic";
        } else {
            let text = word!("Ways of LTspice to begin or end a run (startup, steady, nodiscard, step) that have no place here");
            models.report.item(Level::Lost, text, o.as_str());
        }
    }
    let part = |of: &str| match text::number(of) {
        Some(v) => text::value(v / 1000.0).replace('M', "Meg"),
        None => format!("{{({})/1000}}", of.trim_matches(['{', '}'])),
    };
    let is_zero = |w: &str| text::number(w) == Some(0.0);
    match words.len() {
        0 => {}
        1 => words.insert(0, part(&words[0])),
        _ if is_zero(&words[0]) => {
            // LTspice takes the longest step then.
            words[0] = match words.get(3).filter(|w| !is_zero(w)) {
                Some(step) => step.clone(),
                None => part(&words[1]),
            };
        }
        _ => {}
    }
    if words.len() > 3 && is_zero(&words[3]) {
        words.truncate(3);
    }
    format!(".tran {}{more}", words.join(" "))
}

/// Words, where what is in brackets stays together.
fn split(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut depth = 0;
    for c in s.chars().chain([' ']) {
        depth += i32::from(matches!(c, '{' | '(')) - i32::from(matches!(c, '}' | ')'));
        if depth <= 0 && c.is_whitespace() {
            if !now.is_empty() {
                out.push(std::mem::take(&mut now));
            }
        } else {
            now.push(c);
        }
    }
    out
}

/// A text that only people read must not begin like a command.
pub fn harmless(content: &str) -> String {
    let lines = content.lines().map(|l| if l.trim_start().starts_with('.') { format!("; {l}") } else { l.to_owned() });
    lines.collect::<Vec<_>>().join("\n")
}
