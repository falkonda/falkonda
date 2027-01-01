//! The ways inside of a processor's case, from the list that its maker publishes.
//!
//! Such lists are tables with a line for each ball: AMD's tools write one with the least and the most picoseconds,
//! others print millimetres or mils. What the columns are is found by what stands in them, so a table that is copied
//! out of a PDF or a spreadsheet does as well as a file. On the board the pads keep it as their length to the die,
//! which KiCad knows, too.

use crate::{Options, check};
use ecad_advice::Advisor;
use ecad_board::{Board, EditError};
use ecad_channel::INSIDE;
use std::collections::{HashMap, HashSet};

/// What one of a column's numbers is in millimetres on the board.
fn unit(words: &str) -> Option<f64> {
    let words = words.to_lowercase();
    let is = |w: &str| words.split(|c: char| !c.is_alphanumeric() && c != 'µ').any(|t| t == w);
    let all: [(&[&str], f64); 6] = [
        (&["ps"], 1.0 / INSIDE.1),
        (&["ns"], 1000.0 / INSIDE.1),
        (&["mm"], 1.0),
        (&["um", "µm"], 1e-3),
        (&["mil", "mils"], 0.0254),
        (&["inch", "inches"], 25.4),
    ];
    all.iter().find(|(names, _)| names.iter().any(|n| is(n))).map(|u| u.1)
}

/// A number with or without its unit behind it.
fn number(cell: &str) -> Option<(f64, Option<f64>)> {
    let end = cell.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-' | '+')).unwrap_or(cell.len());
    let (value, rest) = (cell[..end].parse::<f64>().ok()?, cell[end..].trim());
    match rest.is_empty() {
        true => Some((value, None)),
        false => unit(rest).map(|u| (value, Some(u))),
    }
}

/// How long the way is from each of these pads to the die, in millimetres, by a table. Of several numbers for a pad, as
/// the least and the most, it is the middle.
pub fn lengths(table: &str, pads: &HashSet<&str>) -> Result<Vec<(String, f64)>, String> {
    let split = [',', ';', '\t'].into_iter().max_by_key(|c| table.matches(*c).count()).filter(|c| table.contains(*c));
    let cells = |line: &str| -> Vec<String> {
        let clean = |c: &str| c.trim().trim_matches('"').trim().to_owned();
        split.map_or_else(|| line.split_whitespace().map(clean).collect(), |s| line.split(s).map(clean).collect())
    };
    let rows: Vec<Vec<String>> = table.lines().map(cells).collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let hits = |c: usize| rows.iter().filter(|r| r.get(c).is_some_and(|t| pads.contains(t.as_str()))).count();
    let of_pads = (0..width).max_by_key(|&c| (hits(c), std::cmp::Reverse(c))).filter(|&c| hits(c) > 0);
    let of_pads = of_pads.ok_or("None of its lines begins with a pad of the processor, such as A1")?;
    let first = rows.iter().position(|r| r.get(of_pads).is_some_and(|t| pads.contains(t.as_str()))).unwrap_or(0);
    // The heading of a column, or a unit that stands somewhere above all of them.
    let heading = |c: usize| rows[..first].iter().rev().find_map(|r| unit(r.get(c)?));
    let above = rows[..first].iter().flatten().find_map(|t| unit(t));
    let units: Vec<Option<f64>> = (0..width).map(heading).collect();
    let is_headed = units.iter().any(Option::is_some) && split.is_some();
    let mut out: HashMap<&str, f64> = HashMap::new();
    for row in &rows[first..] {
        let Some(&pad) = row.get(of_pads).and_then(|t| pads.get(t.as_str())) else { continue };
        let of_cell = |(c, cell): (usize, &String)| {
            let (value, own) = number(cell).filter(|_| c != of_pads)?;
            Some(value * own.or(units[c]).or(above.filter(|_| !is_headed))?)
        };
        let all: Vec<f64> = row.iter().enumerate().filter_map(of_cell).filter(|v| (0.0..100.0).contains(v)).collect();
        if !all.is_empty() {
            out.insert(pad, all.iter().sum::<f64>() / all.len() as f64);
        }
    }
    if out.is_empty() {
        return Err("It does not say what its numbers are: the head of a column has to name ps, mm, um or mil".to_owned());
    }
    let mut out: Vec<(String, f64)> = out.into_iter().map(|(p, v)| (p.to_owned(), v)).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// What a list did.
#[derive(Clone, Debug)]
pub struct Given {
    /// The processor, and how many of its pads have a length now.
    pub part: u32,
    pub pads: usize,
}

/// Gives the pads of the processor that uses the memories their lengths to the die. It is one step to undo.
pub fn give(board: &mut Board, advisor: &Advisor, table: &str) -> Result<Given, String> {
    let nobody = Options { only: Some(HashSet::new()), ..Options::default() };
    let mut parts: Vec<u32> = check(advisor, board, &nobody, None).iter().filter_map(|b| b.controller).collect();
    parts.sort_unstable();
    parts.dedup();
    let mut problem = "No memory with its processor is on this board".to_owned();
    let mut best: Option<(u32, Vec<(String, f64)>)> = None;
    for part in parts {
        let pads = board.footprints[part as usize].pads.iter().map(|p| &*p.number).collect();
        match lengths(table, &pads) {
            Ok(all) if best.as_ref().is_none_or(|b| b.1.len() < all.len()) => best = Some((part, all)),
            Ok(_) => {}
            Err(e) => problem = e,
        }
    }
    let (part, all) = best.ok_or(problem)?;
    let long: HashMap<&str, f64> = all.iter().map(|(p, v)| (p.as_str(), *v)).collect();
    let pads = board.footprints[part as usize].pads.iter();
    let nodes: Vec<_> = pads.filter_map(|p| Some((p.node, *long.get(&*p.number)?))).collect();
    let label = format!("Ways inside of {}", board.footprints[part as usize].reference());
    let done = board.edit(label, |e| -> Result<(), EditError> { nodes.iter().try_for_each(|&(node, mm)| e.set_die_length(node, mm)) });
    done.map_err(|e| e.to_string())?;
    Ok(Given { part, pads: nodes.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(table: &str) -> Result<Vec<(String, f64)>, String> {
        lengths(table, &["A1", "A2", "B7"].into())
    }

    fn is(table: &str, wanted: &[(&str, f64)]) {
        let found = read(table).unwrap();
        assert_eq!(found.len(), wanted.len(), "{found:?}");
        assert!(found.iter().zip(wanted).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9), "{found:?}");
    }

    #[test]
    fn reads_tables_as_makers_write_them() {
        // The least and the most, between columns with other numbers.
        is("IO Bank,Pin Number,Site Type,Min Trace Delay (ps),Max Trace Delay (ps)\n66,A1,IO_L1,68.6,71.4\n66,\"B7\",IO_L2,35,35\n", &[("A1", 10.0), ("B7", 5.0)]);
        is("Ball\tName\tLength (mils)\nA2\tDQ0\t500\nZZ9\tDQ1\t400\n", &[("A2", 12.7)]);
        is("A1 DQ0 7.5mm\nA2 DQ1 1500um\n", &[("A1", 7.5), ("A2", 1.5)]);
        is("All lengths in mm\nA1 7.5\nA2 8\n", &[("A1", 7.5), ("A2", 8.0)]);
    }

    #[test]
    fn says_what_it_lacks() {
        assert!(read("A1,5\nA2,6\n").unwrap_err().contains("ps, mm"));
        assert!(read("C1,5 mm\n").unwrap_err().contains("such as A1"));
        assert!(read("").is_err());
    }
}
