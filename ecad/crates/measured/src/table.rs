//! Tables as text. Every maker of oscilloscopes has another head above the numbers, some beside them. So the
//! numbers are found first, in the middle of the file, and then all else is read as what it says about them.

use ecad_say::{Said, say};
use crate::curve::{Channel, Curve, Measured, Times, Unit};
use crate::open::{Beside, Settings};
use crate::words::{Counts, amount, named, number, plain, unit};
use std::path::Path;

/// Lines that are looked at to find the columns with numbers.
const LOOKED: usize = 24;
/// Lines above the numbers that are read, and columns.
const HEAD: usize = 400;
const WIDEST: usize = 400;
/// Lines beside which something else may stand.
const ASIDE: usize = 40;
/// How far a time may be from an even step, as a part of what one digit of it is.
const COARSE: f64 = 2.0;

/// How the numbers are written.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Style {
    split: char,
    has_comma: bool,
}

const STYLES: [Style; 6] = [
    Style { split: ',', has_comma: false },
    Style { split: ';', has_comma: false },
    Style { split: '\t', has_comma: false },
    Style { split: ';', has_comma: true },
    Style { split: '\t', has_comma: true },
    Style { split: ' ', has_comma: false },
];

impl Style {
    fn cells<'a>(self, line: &'a str) -> Vec<&'a str> {
        let clean = |c: &'a str| c.trim().trim_matches('"').trim();
        match self.split {
            ' ' => line.split_whitespace().collect(),
            split if line.contains('"') => {
                let mut is_in = false;
                let at = |c: char| {
                    is_in ^= c == '"';
                    c == split && !is_in
                };
                line.split(at).map(clean).collect()
            }
            split => line.split(split).map(clean).collect(),
        }
    }

    /// The columns that hold a number in each of these lines, and how well the lines are understood like that.
    fn columns(self, lines: &[&str]) -> (f64, Vec<usize>) {
        let rows: Vec<Vec<&str>> = lines.iter().map(|l| self.cells(l)).collect();
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0).min(WIDEST);
        let count = |c: usize| rows.iter().filter(|r| r.get(c).is_some_and(|t| is_number(t, self.has_comma))).count();
        let own: Vec<usize> = (0..wide).filter(|c| 2 * count(*c) > rows.len()).collect();
        let filled: usize = rows.iter().map(|r| r.iter().filter(|t| !t.is_empty()).count()).sum();
        let known: usize = own.iter().map(|c| count(*c)).sum();
        (known as f64 / filled.max(1) as f64, own)
    }
}

fn is_number(text: &str, has_comma: bool) -> bool {
    number(text, has_comma).is_some() || matches!(text, "X" | "x") || clock(text).is_some()
}

/// A time of day with its date, `2026-12-31T21:40:22.123456789+00:00`, in seconds of that day.
fn clock(text: &str) -> Option<f64> {
    let (date, rest) = text.split_once(['T', ' '])?;
    if date.len() != 10 || date.split('-').count() != 3 {
        return None;
    }
    let rest = rest.trim_end_matches('Z').split('+').next()?;
    let mut parts = rest.splitn(3, ':');
    let mut next = || parts.next()?.parse::<f64>().ok();
    Some(next()? * 3600.0 + next()? * 60.0 + next()?)
}

/// Whether a file looks like such a table from its first lines.
pub fn is_one(head: &str) -> bool {
    let mut lines: Vec<&str> = head.lines().filter(|l| !l.trim().is_empty()).collect();
    // The last line may be cut off.
    if lines.len() > 3 {
        lines.pop();
    }
    let last = &lines[lines.len() - lines.len().min(3)..];
    lines.len() > 2 && find(last).is_some_and(|(_, own)| !own.is_empty())
}

fn find(lines: &[&str]) -> Option<(Style, Vec<usize>)> {
    let all = STYLES.iter().map(|s| (*s, s.columns(lines))).filter(|(_, (_, own))| !own.is_empty());
    // The first of equal ones.
    let best = all.rev().max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.1.1.len().cmp(&b.1.1.len())))?;
    Some((best.0, best.1.1))
}

/// What the head says, by names of small letters.
#[derive(Default)]
struct Facts(Vec<(String, String)>);

impl Facts {
    fn add(&mut self, cells: &[&str]) {
        for (i, cell) in cells.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            let cell = cell.trim_start_matches([';', '#', '%', ' ']);
            let next = cells.get(i + 1).copied().unwrap_or("");
            if let Some((name, value)) = cell.split_once(['=', ':']).filter(|(_, v)| !v.trim().is_empty()) {
                self.0.push((plain(name), value.trim().to_owned()));
            } else if !next.is_empty() {
                self.0.push((plain(cell), next.to_owned()));
            }
        }
    }

    fn find(&self, names: &[&str]) -> Option<(f64, bool)> {
        let of = |name: &&str| {
            let own = self.0.iter().filter(|(n, _)| n == name || n.strip_suffix("hz") == Some(name) || n.strip_suffix('s') == Some(name));
            own.filter_map(|(n, v)| amount(v).map(|(v, is_rate)| (v, is_rate || n.ends_with("hz")))).next()
        };
        names.iter().find_map(of)
    }

    /// The time between two samples, in seconds.
    fn step(&self) -> Option<f64> {
        const STEPS: [&str; 11] = [
            "sampleinterval", "samplinginterval", "samplingperiod", "sampleperiod", "timeinterval", "tinc", "xinc", "xincrement", "increment", "clock",
            "resolution",
        ];
        const RATES: [&str; 5] = ["samplerate", "samplingrate", "samplingfrequency", "samplefrequency", "samplespersecond"];
        let step = self.find(&STEPS).map(|(v, is_rate)| if is_rate { 1.0 / v } else { v });
        step.or_else(|| self.find(&RATES).map(|(v, _)| 1.0 / v)).filter(|s| s.is_finite() && *s > 0.0)
    }

    fn start(&self) -> Option<f64> {
        self.find(&["xorg", "xorigin", "xstart", "t0", "start"]).map(|f| f.0)
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// Who writes files like that.
fn maker(head: &str) -> Said {
    let small = head.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| small.contains(w));
    match () {
        () if has(&["digilent"]) => Said::same("Digilent WaveForms"),
        () if has(&["libsigrok"]) => Said::same("sigrok"),
        () if has(&["dsview", "dslogic"]) => Said::same("DSView"),
        () if has(&["lecroy"]) => Said::same("LeCroy"),
        () if has(&["model number,sds", "siglent"]) => Said::same("Siglent"),
        () if has(&["infiniium", "keysight", "agilent", "x-axis,"]) => Said::same("Keysight"),
        () if has(&["tektronix", "pt fmt,", "yzero,", "probe atten,", "model,mdo", "model,mso", "model,dpo", "model,tbs", "model,tds", "firmware version,fv"]) => Said::same("Tektronix"),
        () if has(&["\nin s,", "ch1 in v", "c1 in v", "signalresolution", "hardwarexstart"]) || small.starts_with("in s,") => Said::same("Rohde & Schwarz"),
        () if has(&["#channel:", "#clock="]) => Said::same("Hantek"),
        () if has(&["rigol", "number of data points", "x,ch", "time(s),ch1v", "tinc =", "increment,", "\nsecond,volt"]) => Said::same("Rigol"),
        () if has(&["time,channel ", "time;channel ", "time, channel "]) => Said::same("PicoScope"),
        () if has(&["trigger [s],", "time [s],", "time[s],"]) => Said::same("Saleae"),
        () if has(&["memory length", "gds-"]) => Said::same("GW Instek"),
        () => say!("a table"),
    }
}

struct Column {
    at: usize,
    name: String,
    counts: Option<Counts>,
}

/// Reads such a table. The file beside it may hold its head.
pub fn read(text: &str, path: &Path, beside: Beside, settings: &Settings) -> Result<Measured, Said> {
    let lines: Vec<&str> = text.lines().collect();
    let filled: Vec<&str> = lines.iter().copied().filter(|l| !l.trim().is_empty()).collect();
    if filled.len() < 3 {
        return Err(say!("There are no measured values in this file."));
    }
    let middle = filled.len() / 2;
    let looked = &filled[middle..(middle + LOOKED).min(filled.len())];
    let Some((style, own)) = find(looked) else {
        return Err(say!("There are no columns with numbers in this file."));
    };
    let parsed = |line: &str| -> Vec<Option<f64>> {
        let cells = style.cells(line);
        own.iter().map(|c| cells.get(*c).and_then(|t| number(t, style.has_comma).or_else(|| clock(t)))).collect()
    };
    let is_row = |line: &&str| {
        let cells = style.cells(line);
        let known = own.iter().filter(|c| cells.get(**c).is_some_and(|t| is_number(t, style.has_comma))).count();
        known > 0 && cells.get(own[0]).is_some_and(|t| is_number(t, style.has_comma)) && 2 * known >= own.len()
    };
    let begins = |i: usize| lines[i..].iter().filter(|l| !l.trim().is_empty()).take(3).all(is_row) && is_row(&lines[i]);
    let start = (0..lines.len()).find(|i| begins(*i)).ok_or_else(|| say!("There are no rows with numbers in this file."))?;

    // The head, above and beside the numbers.
    let head: Vec<Vec<&str>> = lines[..start].iter().skip(start.saturating_sub(HEAD)).map(|l| style.cells(l)).collect();
    let mut facts = Facts::default();
    head.iter().zip(&lines[start.saturating_sub(HEAD)..start]).for_each(|(cells, line)| {
        // Lines of remarks are no rows of the table.
        match line.trim_start().starts_with([';', '#', '%']) {
            true => line.trim().split(", ").for_each(|part| facts.add(&[part])),
            false => facts.add(cells),
        }
    });
    let asides: Vec<Vec<&str>> = lines[start..].iter().take(ASIDE).map(|l| {
        let mut cells = style.cells(l);
        // The numbers of the table itself say nothing about it.
        for c in &own {
            if let Some(cell) = cells.get_mut(*c) {
                *cell = "";
            }
        }
        cells
    }).collect();
    asides.iter().for_each(|cells| facts.add(cells));
    // `Start` and `Increment` stand above their values.
    for pair in head.windows(2) {
        for (name, value) in pair[0].iter().zip(&pair[1]) {
            if matches!(plain(name).as_str(), "start" | "increment") {
                facts.0.push((plain(name), (*value).to_owned()));
            }
        }
    }

    let mut columns: Vec<Column> = own.iter().map(|&at| Column { at, name: String::new(), counts: None }).collect();
    name_columns(&mut columns, &head, &asides, &own);
    let told = head.iter().zip(&lines[start.saturating_sub(HEAD)..start]).rev().find_map(|(_, line)| {
        let (name, rest) = line.trim_start_matches([';', '#', ' ']).split_once(':')?;
        plain(name).starts_with("channels").then(|| rest.split(',').map(|n| n.trim().to_owned()).collect::<Vec<_>>())
    });
    if columns.iter().any(|c| c.counts == Some(Counts::Hertz)) && plain(&columns[0].name) != "time" {
        return Err(say!("This file holds a spectrum, not what happened over time."));
    }

    // The numbers.
    let mut rows: Vec<Vec<f64>> = vec![Vec::new(); own.len()];
    let (mut bad, mut in_a_row) = (0, 0);
    for line in lines[start..].iter().filter(|l| l.contains(|c: char| !c.is_whitespace() && c != style.split)) {
        if !is_row(line) {
            (bad, in_a_row) = (bad + 1, in_a_row + 1);
            if in_a_row > 3 {
                break;
            }
            continue;
        }
        in_a_row = 0;
        parsed(line).into_iter().zip(&mut rows).for_each(|(v, all)| all.push(v.unwrap_or(f64::NAN)));
    }
    let mut out = Measured { from: maker(&lines[..(start + 20).min(lines.len())].join("\n")), ..Measured::default() };
    if bad > 0 && in_a_row <= 3 {
        let what = if bad == 1 { say!("One line") } else { say!("{bad} lines") };
        out.remarks.push(say!("{what} between the numbers could not be read."));
    }

    // Which of them is the time.
    let does_rise = |c: usize| rows[c].windows(2).all(|w| w[1] >= w[0]) && rows[c].last() > rows[c].first();
    let says_time = |c: &Column| match c.counts {
        Some(Counts::Time(_) | Counts::Place) => true,
        Some(_) => false,
        None => plain(&c.name).starts_with("time") || matches!(plain(&c.name).as_str(), "x" | "xaxis" | "sequence" | "index" | "sample" | "samples" | "point" | "t"),
    };
    let first = 0;
    let is_bare = columns[first].name.is_empty() && columns[first].counts.is_none();
    let has_times = columns.len() > 1 && (says_time(&columns[first]) || is_bare && rises_mostly(&rows[first]));
    let is_place = has_times
        && (columns[first].counts == Some(Counts::Place) || matches!(plain(&columns[first].name).as_str(), "sequence" | "index" | "sample" | "samples" | "point"));
    let mut step = settings.step.or_else(|| facts.step());
    let mut begin = facts.start();
    if !has_times && step.is_none() {
        // Some write the numbers alone, and the head into a second file.
        for head in beside(path) {
            let mut more = Facts::default();
            head.lines().take(HEAD).for_each(|l| more.add(&style.cells(l)));
            if let Some(found) = more.step() {
                (step, begin) = (Some(found), more.start());
                if let Some(source) = more.text("source") {
                    columns[0].name = named(source.trim_end_matches(':')).0;
                }
                out.from = maker(&head);
                break;
            }
        }
    }
    let count = rows[0].len();
    let mut end = count;
    let times = match (has_times, is_place) {
        (true, false) => {
            let scale = match columns[first].counts {
                Some(Counts::Time(scale)) => scale,
                _ => 1.0,
            };
            let mut own: Vec<f64> = rows[first].iter().map(|t| t * scale).collect();
            if let Some(back) = own.windows(2).position(|w| w[1] < w[0] || !w[1].is_finite()) {
                if back < 2 {
                    return Err(say!("The times in this file don't go forward."));
                }
                end = back + 1;
                own.truncate(end);
                out.remarks.push(say!("The time starts again within this file. Only the first part is read."));
            }
            if !does_rise(first) && own.last() <= own.first() {
                return Err(say!("The times in this file don't go forward."));
            }
            let known = step.filter(|_| settings.step.is_none());
            evened(own, known)
        }
        (true, true) => {
            let step = step.ok_or_else(no_times)?;
            Times::Even { start: begin.unwrap_or(0.0) + rows[first][0] * step, step }
        }
        (false, _) => Times::Even { start: begin.unwrap_or(0.0), step: step.ok_or_else(no_times)? },
    };

    let from = usize::from(has_times);
    let total = columns.len() - from;
    for (i, column) in columns.iter().enumerate().skip(from) {
        if matches!(column.counts, Some(Counts::Time(_) | Counts::Place)) || has_times && total > 1 && rows[i] == rows[first] {
            continue;
        }
        let mut name = column.name.clone();
        if let Some(told) = told.as_ref().filter(|t| t.len() == total) {
            name.clone_from(&told[i - from]);
        }
        if name.is_empty() || matches!(plain(&name).as_str(), "ampl" | "amplitude" | "value" | "volt") {
            name = match (total, path.file_stem()) {
                (1, Some(stem)) => stem.to_string_lossy().into_owned(),
                _ => format!("CH{}", i + 1 - from),
            };
        }
        let values = &mut rows[i][..end];
        let is_logic = values.iter().all(|v| v.is_nan() || *v == 0.0 || *v == 1.0) && !matches!(column.counts, Some(Counts::Value(Unit::Volts | Unit::Amperes, _)));
        let (unit, scale) = match column.counts {
            _ if is_logic => (Unit::Logic, 1.0),
            Some(Counts::Value(unit, scale)) if unit != Unit::Logic => (unit, scale),
            // Oscilloscopes measure volts, unless they say something else.
            _ => (Unit::Volts, 1.0),
        };
        if !repair(values, &name, &mut out.remarks) {
            out.remarks.push(say!("{name} has no values."));
            continue;
        }
        let values = values.iter().map(|v| (v * scale) as f32).collect();
        out.channels.push(Channel { name, unit, curve: Curve { times: times.clone(), values, holds: is_logic } });
    }
    if out.channels.is_empty() {
        return Err(say!("There are times in this file, but nothing that was measured."));
    }
    Ok(out)
}

fn no_times() -> Said {
    say!("This file doesn't say how much time passes from one value to the next. Tell it with --sampled, such as --sampled 1us.")
}

/// The times of a table without a head: nearly all go forward.
fn rises_mostly(all: &[f64]) -> bool {
    let up = all.windows(2).filter(|w| w[1] > w[0]).count();
    let down = all.windows(2).filter(|w| w[1] < w[0]).count();
    up > 0 && down * 1000 <= all.len()
}

/// Gives the columns their names and units: from the lines right above, or from what stands beside.
fn name_columns(columns: &mut [Column], head: &[Vec<&str>], asides: &[Vec<&str>], own: &[usize]) {
    let last = own.last().copied().unwrap_or(0);
    // Programs of Rigol call each column `Voltage` and name the channels far above.
    let is_channel = |c: &usize, r: &Vec<&str>| r.get(*c).is_some_and(|t| plain(t).strip_prefix("ch").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())));
    let above = head.iter().find(|r| own.len() > 1 && own.iter().skip(1).all(|c| is_channel(c, r)));
    let mut rows = head.iter().rev().filter(|r| r.iter().any(|c| !c.is_empty()));
    for _ in 0..2 {
        let Some(row) = rows.next() else { break };
        // A row of names has one for each column, but maybe not for the time.
        let is_whole = row.len() > last && own.iter().skip(1).all(|c| !row[*c].is_empty()) && (own.len() > 1 || !row[last].is_empty());
        if !is_whole || row.first().is_some_and(|c| c.starts_with([';', '#'])) {
            break;
        }
        let read: Vec<(String, Option<Counts>)> = own.iter().map(|c| named(row[*c])).collect();
        let has_names = columns.iter().any(|c| !c.name.is_empty());
        if has_names && read.iter().any(|(name, _)| !name.is_empty()) {
            break;
        }
        for (column, (name, counts)) in columns.iter_mut().zip(read) {
            if column.name.is_empty() {
                column.name = name;
            }
            column.counts = column.counts.or(counts);
        }
        if columns.iter().skip(1).all(|c| !c.name.is_empty() && c.counts.is_some()) {
            break;
        }
    }
    if let Some(above) = above {
        columns.iter_mut().skip(1).for_each(|c| above[c.at].clone_into(&mut c.name));
    }
    // Beside the numbers: `Source,CH1` and `Vertical Units,V`, for each block of its own.
    for i in 1..columns.len() {
        let (before, at) = (columns[i - 1].at, columns[i].at);
        let from = if i >= 2 { columns[i - 2].at + 1 } else { 0 };
        let says = |what: &str| {
            let of = |row: &Vec<&str>| {
                let place = (from..before.min(row.len())).find(|c| plain(row[*c]) == what)?;
                row.get(place + 1).filter(|v| !v.is_empty()).map(|v| (*v).to_owned())
            };
            asides.iter().find_map(of)
        };
        if at == before + 1 && columns[i].name.is_empty() {
            columns[i].name = says("source").unwrap_or_default();
            if columns[i].counts.is_none() {
                columns[i].counts = says("verticalunits").as_deref().and_then(unit);
                if columns[i - 1].counts.is_none() {
                    columns[i - 1].counts = says("horizontalunits").as_deref().and_then(unit);
                }
            }
        }
    }
}

/// Times that go in even steps as far as their digits tell. Many write too few digits, so that several samples in
/// a row have the same time. `known` is the step that the head says.
fn evened(times: Vec<f64>, known: Option<f64>) -> Times {
    let count = times.len();
    let (first, last) = (times[0], times[count - 1]);
    let step = (last - first) / (count - 1).max(1) as f64;
    // What the last digit of a time is worth, as far as is seen.
    let digit = times.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min);
    let off = |step: f64| times.iter().enumerate().map(|(i, t)| (t - first - step * i as f64).abs()).fold(0.0, f64::max);
    // Times before and after a power of ten have digits of another worth.
    let same = times.windows(2).filter(|w| w[1] == w[0]).count();
    let longest = times.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    let coarse = if 2 * same > count { COARSE * longest } else if digit > 1.5 * step { COARSE * digit } else if count > 50 { 0.6 * step } else { 0.01 * step };
    if let Some(known) = known
        && (known / step - 1.0).abs() < 0.01
        && off(known) < coarse
    {
        return Times::Even { start: first, step: known };
    }
    if step > 0.0 && off(step) < coarse { Times::Even { start: first, step } } else { Times::At(times) }
}

/// Fills in what is missing with what was before it, and what was out of range with the end of the range.
fn repair(values: &mut [f64], name: &str, remarks: &mut Vec<Said>) -> bool {
    let known = values.iter().filter(|v| v.is_finite());
    let (low, high) = known.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    if low > high {
        return false;
    }
    let (mut last, mut over) = (values.iter().copied().find(|v| v.is_finite()).unwrap_or(low), 0);
    for v in values.iter_mut() {
        if v.is_infinite() {
            over += 1;
            *v = if *v > 0.0 { high } else { low };
        } else if v.is_nan() {
            *v = last;
        }
        last = *v;
    }
    if over > 0 {
        let percent = (100.0 * over as f64 / values.len() as f64).max(0.1);
        remarks.push(say!("{name} went beyond the range of the instrument for {percent:.1} % of the time."));
    }
    true
}
