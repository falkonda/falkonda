//! Reads the finished text again, as a control would, and says what the machine does. It shares nothing with the writer, so that a mistake there
//! shows. What it doesn't know is an error, never a guess.
use crate::tools::Control;
use crate::way::{Go, Move};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Did { /** Line of the text, from 0. */ pub line: usize, pub m: Move, /** Number of the tool in the spindle. */ pub tool: usize, /** Turns a minute; 0 when it stands. */ pub turns: f64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong { pub line: usize, pub say: String }

/// Every move, from the zero point. `known` = the tool that is in at the beginning, for controls without a changer. A move before a height is
/// known starts at `None`.
pub fn read(text: &str, c: Control, known: usize) -> Result<Vec<Did>, Wrong> {
    let mut at: [Option<f64>; 3] = [None; 3];
    let (mut go, mut feed, mut turns, mut on) = (None::<u32>, 0.0f64, 0.0f64, false);
    let (mut tool, mut next) = (if c.one_each() { known } else { 0 }, 0usize);
    let (mut units, mut away, mut level, mut offset, mut ended) = (false, false, false, c == Control::Grbl, false);
    let mut out = vec![];
    for (line, raw) in text.lines().enumerate() {
        let bad = |s: String| Wrong { line, say: s };
        if raw.len() > 80 { return Err(bad("The line is too long".into())); }
        if !raw.is_ascii() { return Err(bad("Letters that a control can't show".into())); }
        let l = strip(raw, c).map_err(&bad)?;
        let l = l.trim();
        if l.is_empty() || l == "%" { continue; }
        if ended { return Err(bad("Something follows the end".into())); }
        let supa = l.contains("SUPA");
        let words = words(&l.replace("SUPA", "")).map_err(&bad)?;
        let (mut home, mut machine, mut inc) = (false, supa, false);
        let mut to: [Option<f64>; 3] = [None; 3];
        let (mut ij, mut any) = ([None::<f64>; 2], false);
        let mut change = false;
        if matches!(words.first(), Some(('O', _))) { if words.len() == 1 && matches!(c, Control::Fanuc | Control::Haas) { continue; } return Err(bad("A program number where none belongs".into())); }
        for (w, v) in &words {
            let whole = |v: f64| (v.fract() == 0.0 && v >= 0.0).then_some(v as u32);
            match w {
                'G' => match (v * 10.0).round() as i64 {
                    0 => go = Some(0), 10 => go = Some(1), 20 => go = Some(2), 30 => go = Some(3),
                    170 => level = true, 210 | 710 => units = true, 900 => away = false, 910 => { away = true; inc = true; } 911 if matches!(c, Control::Mach | Control::LinuxCnc) => {}
                    280 if c == Control::Fanuc => home = true, 530 if c == Control::Haas => machine = true,
                    430 if c != Control::Grbl && c != Control::Siemens => offset = true, 400 | 490 | 800 | 940 | 540 => {} 640 if c == Control::LinuxCnc => {} 600 if c == Control::Siemens => {}
                    _ => return Err(bad(format!("G{v} is not known"))),
                },
                'M' => match whole(*v) { Some(3) => on = true, Some(5) => on = false, Some(6) if !c.one_each() => change = true, Some(2 | 30) => ended = true, _ => return Err(bad(format!("M{v} is not known"))) },
                'T' => next = whole(*v).ok_or_else(|| bad("A tool without a number".into()))? as usize,
                'H' => if whole(*v) != Some(tool as u32) { return Err(bad("The length of another tool".into())); },
                'D' if c == Control::Siemens => if whole(*v) == Some(1) { offset = true; } else if whole(*v) != Some(0) || !supa { return Err(bad("The length of another tool".into())); },
                'S' => turns = *v,
                'F' => { if *v <= 0.0 { return Err(bad("No feed".into())); } feed = *v; }
                'P' | 'Q' if c == Control::LinuxCnc && words.iter().any(|w| *w == ('G', 64.0)) => {}
                'X' => { to[0] = Some(*v); any = true; } 'Y' => { to[1] = Some(*v); any = true; } 'Z' => { to[2] = Some(*v); any = true; }
                'I' => ij[0] = Some(*v), 'J' => ij[1] = Some(*v),
                _ => return Err(bad(format!("{w} is not known"))),
            }
        }
        if change { if on { return Err(bad("The tool is changed while it turns".into())); } if next == 0 { return Err(bad("No tool was called".into())); } tool = next; offset = false; at[2] = None; }
        if !any { if home || machine { return Err(bad("Nowhere to go".into())); } continue; }
        if home || machine {
            // all the way up, and only that
            if to != [None, None, Some(0.0)] || home && !inc { return Err(bad("Only straight up to the end is allowed".into())); }
            at[2] = None;
            continue;
        }
        if !units || !level { return Err(bad("It moves before the units and the plane are said".into())); }
        if away { return Err(bad("A move in steps instead of places".into())); }
        let Some(g) = go else { return Err(bad("A move without saying how".into())) };
        if g != 0 && (feed <= 0.0) { return Err(bad("It cuts without a feed".into())); }
        if g != 0 && (!on || turns <= 0.0) { return Err(bad("It cuts while the spindle stands".into())); }
        if to[2].is_some() && !offset { return Err(bad("The length of the tool isn't known yet".into())); }
        let new = [0, 1, 2].map(|k| to[k].or(at[k]));
        if to[0].is_some() || to[1].is_some() {
            // across only once it is known how high it is, or all the way up
            if g != 0 && new.iter().any(Option::is_none) { return Err(bad("It cuts from a place that isn't known".into())); }
        }
        let how = match g {
            0 => { if at[2].is_some() && to[2].is_some() && (to[0].is_some_and(|v| Some(v) != at[0]) || to[1].is_some_and(|v| Some(v) != at[1])) { return Err(bad("A rapid move across and down at once".into())); } Go::Rapid }
            1 => Go::Line,
            _ => {
                let (Some(x), Some(y)) = (at[0], at[1]) else { return Err(bad("An arc from a place that isn't known".into())) };
                if ij == [None; 2] { return Err(bad("An arc without its middle".into())); }
                let mid = [x + ij[0].unwrap_or(0.0), y + ij[1].unwrap_or(0.0)];
                let (r0, r1) = ((x - mid[0]).hypot(y - mid[1]), (new[0].unwrap_or(x) - mid[0]).hypot(new[1].unwrap_or(y) - mid[1]));
                // Grbl: five thousandths, and a tenth of a percent
                if (r0 - r1).abs() > 0.004 { return Err(bad(format!("The arc doesn't close: {r0:.4} and {r1:.4}"))); }
                Go::Arc { mid, left: g == 3 }
            }
        };
        if g < 2 && ij != [None; 2] { return Err(bad("A middle without an arc".into())); }
        at = new;
        if let [Some(x), Some(y), Some(z)] = at { out.push(Did { line, m: Move { to: [x, y, z], go: how, feed: if g == 0 { 0.0 } else { feed } }, tool, turns: if on { turns } else { 0.0 } }); }
    }
    if !ended { return Err(Wrong { line: text.lines().count().saturating_sub(1), say: "The end is missing".into() }); }
    Ok(out)
}
fn strip(l: &str, c: Control) -> Result<String, String> {
    if c == Control::Siemens { return Ok(l.split(';').next().unwrap_or("").into()); }
    let mut s = String::new();
    let mut inside = false;
    for ch in l.chars() { match ch { '(' if inside => return Err("A remark in a remark".into()), '(' => inside = true, ')' if !inside => return Err("A bracket too many".into()), ')' => inside = false, ch if !inside => s.push(ch), _ => {} } }
    if inside { return Err("A remark without an end".into()); }
    Ok(s)
}
fn words(l: &str) -> Result<Vec<(char, f64)>, String> {
    let mut o = vec![];
    let mut it = l.chars().filter(|c| !c.is_whitespace()).peekable();
    while let Some(w) = it.next() {
        if !w.is_ascii_uppercase() { return Err(format!("{w} is not a word")); }
        let mut n = String::new();
        while let Some(c) = it.next_if(|c| c.is_ascii_digit() || matches!(c, '-' | '.')) { n.push(c); }
        let v: f64 = n.parse().map_err(|_| format!("{w}{n} is not a number"))?;
        // without a point the older ones read thousandths
        if "XYZIJF".contains(w) && !n.contains('.') { return Err(format!("{w}{n} has no point")); }
        o.push((w, v));
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_sees_what_is_wrong() {
        let head = "G21 G17 G90 G94 G54\nS1000 M3\nG0 Z5.\nG0 X0. Y0.\n";
        let ok = |s: &str| read(&format!("{head}{s}\nM5\nM2\n"), Control::Grbl, 1);
        let l = ok("G1 Z-1. F100.\nX10.\nG3 X10. Y10. I0. J5.").unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(l[3].m, Move { to: [10.0, 10.0, -1.0], go: Go::Arc { mid: [10.0, 5.0], left: true }, feed: 100.0 });
        for s in ["G1 Z-1.", "G1 Z-1 F100.", "G4 P1", "G0 X5. Z-3.", "G1 X5. F100.\nG2 X9. Y9. I1. J0.", "X5. (open", "M8", "T2 M6", "G1 X5. F0.", "G91\nG1 X5. F10."] { assert!(ok(s).is_err(), "{s}"); }
        assert!(read("G21 G17 G90 G94\nG0 Z5.\nX0. Y0.\nG1 Z0. F10.\nM2", Control::Grbl, 1).unwrap_err().say.contains("spindle"));
        assert!(read("G21 G17 G90\nT1 M6\nS1 M3\nG0 Z5.\nM30", Control::Mach, 1).unwrap_err().say.contains("length"));
        assert!(read(head, Control::Grbl, 1).unwrap_err().say.contains("end"));
    }
}
