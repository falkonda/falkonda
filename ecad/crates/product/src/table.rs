//! Reads a table of wires: the one that [`crate::cables::wires_csv`] writes, also after a spreadsheet had it, and those of
//! others with the usual heads.

use crate::cables::{BRAID, Harness};
use crate::color::Color;
use crate::family::WIRES;
use crate::file::End;
use crate::loose::{Loose, LooseShield, LooseWire, Tip};

/// The cells of a table. Spreadsheets of some countries put `;` between them, and others copy with tabs.
fn cells(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
    let mark = [';', '\t', ','].into_iter().max_by_key(|m| head.matches(*m).count()).unwrap_or(',');
    let mut rows = vec![vec![String::new()]];
    let mut is_quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("there is one");
        let cell = row.last_mut().expect("there is one");
        match c {
            '"' if is_quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if is_quoted || cell.trim().is_empty() => is_quoted = !is_quoted,
            '\r' if !is_quoted => {}
            '\n' if !is_quoted => rows.push(vec![String::new()]),
            c if c == mark && !is_quoted => row.push(String::new()),
            c => cell.push(c),
        }
    }
    rows.iter_mut().flatten().for_each(|c| *c = c.trim().to_owned());
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    (rows, mark)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Column {
    Cable,
    End(usize),
    Pin(usize),
    Net(usize),
    Thick,
    Gauge,
    /// Millimetres in one of it.
    Length(f64),
    Cut(f64),
    Number,
    Colour,
    Twisted,
    Inside,
}

/// What a column is by its head, with how many ends came before it.
fn column(head: &str, side: &mut usize, pins: &mut usize, nets: &mut usize) -> Option<Column> {
    let all = head.to_lowercase().replace(['_', '-', '(', ')', '[', ']', '.', '/'], " ");
    let words: Vec<&str> = all.split_whitespace().collect();
    let has = |w: &[&str]| w.iter().any(|w| words.contains(w));
    let unit = if has(&["cm"]) { 10.0 } else if has(&["m", "metres", "meters"]) { 1000.0 } else if has(&["in", "inch", "inches"]) { 25.4 } else if has(&["ft", "feet"]) { 304.8 } else { 1.0 };
    let side_of = if has(&["from", "source", "start"]) { Some(0) } else if has(&["to", "destination", "dest", "target"]) { Some(1) } else { None };
    if has(&["twisted", "twist", "pair"]) {
        return Some(Column::Twisted);
    }
    if has(&["inside", "jacket"]) {
        return Some(Column::Inside);
    }
    if has(&["cut"]) {
        return Some(Column::Cut(unit));
    }
    if has(&["pin", "pos", "position", "cavity", "terminal", "contact"]) {
        let at = side_of.unwrap_or(*pins);
        *pins += 1;
        return (at < 2).then_some(Column::Pin(at));
    }
    if has(&["length", "len"]) {
        return Some(Column::Length(unit));
    }
    if has(&["awg", "gauge"]) {
        return Some(Column::Gauge);
    }
    if has(&["mm2", "mm²", "area", "section", "cross"]) {
        return Some(Column::Thick);
    }
    if has(&["colour", "color", "colours", "colors"]) {
        return Some(Column::Colour);
    }
    if has(&["net", "signal", "function", "label"]) {
        let at = side_of.unwrap_or(*nets);
        *nets += 1;
        return (at < 2).then_some(Column::Net(at));
    }
    if let Some(at) = side_of.or_else(|| has(&["connector", "plug"]).then_some(*side)) {
        *side += 1;
        return (at < 2).then_some(Column::End(at));
    }
    if has(&["cable", "harness", "bundle"]) {
        return Some(Column::Cable);
    }
    has(&["wire", "no", "nr", "number", "#", "id"]).then_some(Column::Number)
}

/// Copper by its American size: each step of it is a little less than 21 % thinner.
pub fn of_gauge(awg: f64) -> f64 {
    let known = WIRES.iter().find(|w| w.1.trim_start_matches("AWG ").parse() == Ok(awg));
    known.map_or_else(|| ((0.012_668 * 92f64.powf((36.0 - awg) / 19.5)) * 1000.0).round() / 1000.0, |w| w.0)
}

/// `Main.J3`, or the plug of a cable that belongs to no board.
pub fn plug(text: &str) -> End {
    End::parse(text).unwrap_or_else(|| End::new("", text))
}

/// Reads all harnesses of a table. `name` is for those that have none there.
pub fn read(text: &str, name: &str) -> Result<Vec<Harness>, String> {
    let (rows, mark) = cells(text);
    let mut rows = rows.into_iter().enumerate();
    let (_, head) = rows.next().ok_or("the table is empty")?;
    let (mut side, mut pins, mut nets) = (0, 0, 0);
    let mut columns: Vec<Option<Column>> = head.iter().map(|h| column(h, &mut side, &mut pins, &mut nets)).collect();
    // With pins in one column only, it belongs to the plug before it.
    if pins == 1 && let Some(i) = columns.iter().position(|c| matches!(c, Some(Column::Pin(_)))) {
        let before = columns[..i].iter().rev().find_map(|c| if let Some(Column::End(k)) = c { Some(*k) } else { None });
        columns[i] = Some(Column::Pin(before.unwrap_or(0)));
    }
    for (wanted, what) in [(Column::End(0), "From"), (Column::End(1), "To")] {
        if !columns.contains(&Some(wanted)) {
            return Err(format!("the table has no column “{what}” for the plug at that end of a wire. Its heads are: {}", head.join(", ")));
        }
    }
    let mut all: Vec<Loose> = Vec::new();
    for (line, cells) in rows {
        let cell = |c: Column| columns.iter().position(|x| *x == Some(c)).and_then(|i| cells.get(i)).map_or("", String::as_str);
        let wrong = |what: &str, text: &str| format!("line {}: {text} is no {what}", line + 1);
        // A comma in a number where the cells are parted by something else.
        let number = |text: &str, what: &str| -> Result<Option<f64>, String> {
            let text = if mark == ',' { text.to_owned() } else { text.replace(',', ".") };
            let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
            match text[..end].parse::<f64>() {
                _ if text.is_empty() => Ok(None),
                Ok(v) if v > 0.0 => Ok(Some(v)),
                _ => Err(wrong(what, &text)),
            }
        };
        let long = |is_cut: bool| -> Result<Option<f64>, String> {
            let found = columns.iter().zip(&cells).find_map(|(c, text)| match c {
                Some(Column::Length(u)) if !is_cut => Some((text, *u)),
                Some(Column::Cut(u)) if is_cut => Some((text, *u)),
                _ => None,
            });
            let Some((text, unit)) = found else { return Ok(None) };
            Ok(number(text, "length")?.map(|v| ((v * unit) * 10.0).round() / 10.0))
        };
        let has_pins = [0, 1].map(|k| columns.contains(&Some(Column::Pin(k))));
        let tip = |k: usize| -> Option<Tip> {
            let (end, pin) = (cell(Column::End(k)), cell(Column::Pin(k)));
            if end.is_empty() {
                return None;
            }
            if has_pins[k] {
                return Some(if pin.is_empty() { Tip::Splice(end.to_owned()) } else { Tip::Pin(plug(end), pin.to_owned()) });
            }
            // `J1-3` or `J1:3` in one cell.
            let (end, pin) = end.rsplit_once([':', '-']).unwrap_or((end, "1"));
            Some(Tip::Pin(plug(end.trim()), pin.trim().to_owned()))
        };
        let cable = Some(cell(Column::Cable)).filter(|c| !c.is_empty()).unwrap_or(name);
        let at = all.iter().position(|l| l.name == cable).unwrap_or_else(|| {
            all.push(Loose { name: cable.to_owned(), ..Loose::default() });
            all.len() - 1
        });
        let length_mm = long(false)?;
        let inside = Some(cell(Column::Inside).to_owned()).filter(|c| !c.is_empty());
        if cell(Column::Number).eq_ignore_ascii_case(BRAID) {
            let inside = inside.ok_or(format!("line {}: a shield has to say which cable it is around", line + 1))?;
            all[at].shields.push(LooseShield { inside, tips: [tip(0), tip(1)].into_iter().flatten().collect(), length_mm: length_mm.unwrap_or(0.0) });
            continue;
        }
        let (Some(a), Some(b)) = (tip(0), tip(1)) else { return Err(format!("line {}: a wire needs a plug at both ends", line + 1)) };
        let gauge = cell(Column::Gauge);
        let gauge_mm2 = if gauge.to_lowercase().contains("mm") { number(gauge, "size of a wire")? } else { number(gauge.trim_start_matches(|c: char| c.is_alphabetic() || c == ' '), "size of a wire")?.map(of_gauge) };
        let color = cell(Column::Colour);
        let own = cell(Column::Number);
        let digits = |t: &str| t.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok();
        all[at].wires.push(LooseWire {
            tips: [a, b],
            nets: [0, 1].map(|k| cell(Column::Net(k)).to_owned()),
            color: if color.is_empty() { Color::ANY } else { Color::parse(color).ok_or_else(|| wrong("colour of a wire", color))? },
            wire_mm2: number(cell(Column::Thick), "size of a wire")?.or(gauge_mm2),
            length_mm: length_mm.unwrap_or(0.0),
            cut_mm: long(true)?,
            number: digits(own),
            twisted: digits(cell(Column::Twisted)),
            inside,
        });
    }
    if all.iter().all(|l| l.wires.is_empty()) {
        return Err("the table has no wires".to_owned());
    }
    Ok(all.iter().flat_map(Loose::harnesses).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cables::{Foot, wires_csv};

    #[test]
    fn reads_tables_of_others() {
        let text = "Wire No;From Connector;From Pin;To Connector;To Pin;Signal;Color;AWG;Length (cm)\r\n1;J1;1;P2;2;\"GND; main\";black;22;12,5\r\n2;J1;2;P2;1;VIN;Red;AWG 18;12,5\r\n";
        let all = read(text, "motor").unwrap();
        let h = &all[0];
        assert_eq!((all.len(), h.name.as_str(), h.runs.len(), h.plugs.len()), (1, "motor", 2, 2));
        assert_eq!(h.runs[0].feet[1], Foot::Pin(End::new("", "P2"), "2".into()));
        assert_eq!((h.runs[0].length_mm, h.runs[0].wire_mm2, h.runs[1].wire_mm2), (125.0, Some(0.34), Some(0.75)));
        assert_eq!((h.runs[0].nets[0].as_str(), h.runs[1].color.code().as_str()), ("GND; main", "RD"));
        assert_eq!(read(&wires_csv(&all), "x").unwrap()[0].runs, h.runs);
        // Both in one cell.
        let all = read("from,to,colour\nJ1:3,J2:4,BU\n", "x").unwrap();
        assert_eq!(all[0].runs[0].feet[0], Foot::Pin(End::new("", "J1"), "3".into()));
        let all = read("from,to,pin\nJ1:3,J2,4\n", "x").unwrap();
        assert_eq!(all[0].runs[0].feet, [Foot::Pin(End::new("", "J1"), "3".into()), Foot::Pin(End::new("", "J2"), "4".into())]);
    }

    #[test]
    fn says_what_is_wrong_and_where() {
        let says = |t: &str| read(t, "x").unwrap_err();
        assert!(says("").contains("empty") && says("a,b\n1,2\n").contains("From") && says("From,Pin,To,Pin\n").contains("no wires"));
        assert!(says("From,Pin,To,Pin,Colour\nA,1,B,1,RD\nA,2,B,2,ruby\n").contains("line 3: ruby is no colour"));
        assert!(says("From,Pin,To,Pin\nA,1,,\n").contains("line 2"));
    }

    #[test]
    fn american_sizes() {
        // By the formula of the standard (ASTM B258): AWG 10 has 5.26 mm², AWG 30 0.0509 mm².
        assert!((of_gauge(10.0) - 5.26).abs() < 0.01 && (of_gauge(30.0) - 0.0509).abs() < 0.001);
        assert_eq!(of_gauge(24.0), 0.22);
    }
}
