//! The table of a part in many sizes, the way a spreadsheet has it: its columns, reading one that was pasted or saved as CSV, and writing one.
//! The headings are names of numbers, names of steps (in the part or not) or "Material", and the first column says what each size is called.
use ecad_say::{Said, say};
use crate::materials::{MATERIALS, Material, material};
use crate::part::{Part, Values, Variant};
use crate::steps::Num;
use crate::sums::{evaluate, good_name, number, plain};
use std::collections::BTreeSet;

/// More rows than this are a mistake.
const MOST: usize = 1000;

/// What a column of the table says about each size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Col { /** A number with a name. */ Num(String), /** Whether a step is in it. */ Step(u32), /** What it is made of. */ Material }

/// What a table brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Took { pub new: usize, pub changed: usize, /** Numbers that had to be made for it. Nothing uses them yet. */ pub made: Vec<String>, /** Headings that mean nothing here. */ pub left: Vec<String> }

/// The cells of a table as text. Spreadsheets put tabs between them when they copy; files have commas, or semicolons where a comma is the decimal point.
pub fn cells(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.trim_start_matches('\u{feff}');
    let (mut counts, mut quoted) = ([0usize; 3], false);
    for c in text.trim_start_matches(['\r', '\n']).chars() {
        match c { '"' => quoted = !quoted, '\n' if !quoted => break, '\t' if !quoted => counts[0] += 1, ';' if !quoted => counts[1] += 1, ',' if !quoted => counts[2] += 1, _ => {} }
    }
    let by = if counts[0] > 0 { '\t' } else if counts[1] > 0 { ';' } else if counts[2] > 0 { ',' } else { '\t' };
    let (mut rows, mut row, mut cell, mut quoted, mut it) = (vec![], vec![], String::new(), false, text.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => { cell.push('"'); it.next(); }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => { cell.clear(); quoted = true; }
            '\r' if !quoted => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut cell)); rows.push(std::mem::take(&mut row)); }
            c if c == by && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    for r in &mut rows { for c in r.iter_mut() { *c = c.replace('\u{a0}', " ").trim().to_string(); } while r.last().is_some_and(String::is_empty) { r.pop(); } }
    rows.retain(|r: &Vec<String>| !r.is_empty());
    (rows, by)
}

/// What a file with a table says. Spreadsheets write it in three ways.
pub fn letters(b: &[u8]) -> Result<String, Said> {
    if b.starts_with(b"PK") || b.starts_with(&[0xd0, 0xcf]) { return Err(say!("it is a workbook. Save it as CSV, or copy its cells and paste them here")); }
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    Ok(match b { [0xff, 0xfe, ..] => wide(u16::from_le_bytes), [0xfe, 0xff, ..] => wide(u16::from_be_bytes), _ => std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| char::from(*c)).collect(), str::to_string) })
}

/// A table as text, for a file. The mark at its start tells Excel which letters it has.
pub fn csv(rows: &[Vec<String>]) -> String { format!("\u{feff}{}", joined(rows, ',')) }
/// The same for the clipboard, as spreadsheets want it.
pub fn tabs(rows: &[Vec<String>]) -> String { joined(rows, '\t') }
fn joined(rows: &[Vec<String>], by: char) -> String {
    let q = |s: &str| if s.contains([by, '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    rows.iter().map(|r| r.iter().map(|c| q(c)).collect::<Vec<_>>().join(&by.to_string()) + "\r\n").collect()
}

/// Whether a comma is the decimal point in these cells: it is, unless some number has a real point, or commas where thousands end.
fn commas(rows: &[Vec<String>], by: char) -> bool {
    let figure = |c: &str| c.chars().any(|c| c.is_ascii_digit()) && c.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | ' '));
    let all = || rows.iter().flatten().filter(|c| figure(c));
    let point = |c: &str| match (c.rfind('.'), c.rfind(',')) { (Some(p), Some(k)) => p > k, (Some(_), None) => c.matches('.').count() == 1, _ => c.matches(',').count() > 1 };
    by != ',' && all().any(|c| c.contains(',')) && !all().any(|c| point(c)) || by == ',' && all().any(|c| c.contains(',')) && !all().any(|c| c.contains('.'))
}
/// A number the way a sum is written here.
fn figure(c: &str, comma: bool) -> String {
    let c = c.trim().trim_start_matches('=').replace('−', "-");
    if !c.chars().any(|c| c.is_alphabetic() || matches!(c, '(' | ';')) || c.split_whitespace().count() == 2 {
        if comma { return if c.contains(',') { c.replace('.', "").replace(',', ".") } else { c }; }
        return c.replace(',', "");
    }
    c
}
fn said(c: &str) -> Option<bool> {
    match c.to_lowercase().as_str() {
        "1" | "yes" | "y" | "on" | "true" | "x" | "u" | "unsuppressed" | "resolved" | "with" | "in" | "✓" | "✔" => Some(true),
        "0" | "no" | "n" | "off" | "false" | "-" | "–" | "s" | "suppressed" | "without" | "out" | "✗" => Some(false),
        _ => None,
    }
}
/// A material by its number or its name, whatever case it is written in.
pub fn stuff(name: &str) -> Option<&'static Material> {
    let n = name.trim().to_lowercase();
    if n.starts_with("own") && material(name.trim()).own() { return Some(material(name.trim())); }
    MATERIALS.iter().find(|m| m.id == n || m.name.to_lowercase() == n)
}

/// What the program itself puts beside the sizes.
fn result(h: &str) -> bool { matches!(h.split(['(', '[']).next().unwrap_or("").trim(), "mass" | "weight" | "size x" | "size y" | "size z" | "problem") }

enum Head { Is(Col, /** What one of its numbers is multiplied by. */ &'static str), New(String, &'static str), Left }

impl Part {
    /// The columns of the table: every parameter, and whatever else the rows differ in.
    pub fn cols(&self) -> Vec<Col> {
        let own = |n: &String| self.params.iter().any(|p| p.id == *n);
        let sizes: BTreeSet<&String> = self.variants.iter().flat_map(|q| q.v.keys()).filter(|n| !own(n) && self.named(n).is_some()).collect();
        self.params.iter().map(|p| Col::Num(p.id.clone())).chain(sizes.into_iter().map(|n| Col::Num(n.clone()))).chain(self.steps.iter().filter(|s| self.switched(s.id)).map(|s| Col::Step(s.id))).chain(self.stuffs().then_some(Col::Material)).collect()
    }
    /// What a column is called.
    pub fn col_name(&self, c: &Col) -> String { match c { Col::Num(n) => n.clone(), Col::Step(s) => self.step(*s).map_or(String::new(), |s| s.name.clone()), Col::Material => "Material".into() } }
    /// Names in sketches that could be columns and are none yet.
    pub fn sizes_free(&self) -> Vec<String> {
        let had = self.cols();
        let l: BTreeSet<String> = self.steps.iter().filter_map(|s| s.sketch()).flat_map(|k| k.constraints()).filter(|c| !c.driven).filter_map(|c| c.name.clone()).filter(|n| !had.contains(&Col::Num(n.clone()))).collect();
        l.into_iter().collect()
    }
    /// A named size of a sketch gets a column. All rows have what it is now.
    pub fn size_by_row(&mut self, name: &str) { if let Some(t) = self.named(name).and_then(|a| self.text(&a)) { for q in &mut self.variants { q.v.entry(name.into()).or_insert_with(|| Num(t.clone())); } } }
    /// All rows have the same in this column again, that of row `i`.
    pub fn col_alike(&mut self, i: usize, c: &Col) -> Result<(), Said> { match c { Col::Num(n) => self.share(i, n)?, Col::Step(s) => self.switch_alike(i, *s), Col::Material => self.stuff_alike(i) } self.keep_row(); Ok(()) }
    /// A row goes before the one that is at `to` now.
    pub fn move_variant(&mut self, i: usize, to: usize) {
        if i >= self.variants.len() || to > self.variants.len() || to == i || to == i + 1 { return; }
        for k in 0..self.variants.len() { self.variants[k].no = Some(self.no_of(k)); }
        let now = self.variant.map(|k| self.no_of(k));
        let q = self.variants.remove(i);
        self.variants.insert(if to > i { to - 1 } else { to }, q);
        self.variant = now.and_then(|n| self.place_of(n));
    }

    /// What it is called, with the size that is in use.
    pub fn called(&self) -> String { match self.variant.and_then(|i| self.variants.get(i)).filter(|q| !q.name.is_empty()) { Some(q) => format!("{} {}", self.name, q.name), None => self.name.clone() } }
    /// The row with this lasting number.
    pub fn size_no(&self, no: usize) -> Option<&Variant> { self.place_of(no).and_then(|i| self.variants.get(i)) }
    /// The part in the size with this lasting number.
    pub fn row_no(&self, no: usize) -> Option<Part> { self.row(self.place_of(no)?) }
    /// What the names stand for in every row. Only what has names is looked at, so that a long table costs little.
    pub fn sizes_worked(&self) -> Vec<Values> {
        let mut p = Part { params: self.params.clone(), variants: self.variants.clone(), variant: self.variant, ..Part::default() };
        p.steps = self.steps.iter().filter(|s| s.sketch().is_some_and(|k| k.constraints().iter().any(|c| !c.driven && c.name.is_some()))).cloned().collect();
        let mut out = vec![];
        for q in &self.variants { let v = q.v.clone(); for (k, v) in &v { p.put_text(k, &v.0); } out.push(p.values()); }
        out
    }
    /// A block of cells goes in from this one on, to the right and down, as a spreadsheet does it. Below the last row new ones begin.
    pub fn put_cells(&mut self, i: usize, c: &Col, text: &str) -> Result<Took, Said> {
        let (rows, by) = cells(text);
        let cols = self.cols();
        let from = cols.iter().position(|q| q == c).ok_or(say!("This column is not there any more"))?;
        let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
        if wide > cols.len() - from { return Err(say!("There are {wide} columns in it, and only {} from here on", cols.len() - from)); }
        let mut names: Vec<String> = self.variants.iter().skip(i).take(rows.len()).map(|q| q.name.clone()).collect();
        for n in self.variants.len() + 1.. { if names.len() >= rows.len() { break; } let n = ecad_say::plain!("Variant {n}"); if !self.variants.iter().any(|q| q.name == n) { names.push(n); } }
        let all: Vec<Vec<String>> = std::iter::once(vec![String::from("Name")]).chain(names.into_iter().map(|n| vec![n])).zip(std::iter::once(cols[from..from + wide].iter().map(|c| self.col_name(c)).collect()).chain(rows)).map(|(a, b)| [a, b].concat()).collect();
        self.take_sizes(&joined(&all, if by == ',' { ',' } else { '\t' }))
    }

    /// The table for a spreadsheet, headings first. Every number stands there worked out.
    pub fn sizes_told(&self) -> Vec<Vec<String>> {
        let cols = self.cols();
        let mut out = vec![std::iter::once("Name".to_string()).chain(cols.iter().map(|c| self.col_name(c))).collect::<Vec<_>>()];
        let all = self.sizes_worked();
        for (i, q) in self.variants.iter().enumerate() {
            let vals = &all[i];
            out.push(std::iter::once(q.name.clone()).chain(cols.iter().map(|c| match c { Col::Num(n) => vals.get(n).map_or(String::new(), number), Col::Step(s) => if self.off_in(i, *s) { "no" } else { "yes" }.into(), Col::Material => material(self.stuff_in(i)).name.into() })).collect());
        }
        out
    }

    fn heading(&self, h: &str) -> Head {
        // "wide (mm)" and "wide [in]"
        let (name, unit) = match h.rsplit_once(['(', '[']) {
            Some((n, u)) => match u.trim_end_matches([')', ']']).trim().to_lowercase().as_str() { "mm" | "°" | "deg" | "g" => (n.trim(), ""), "cm" => (n.trim(), "cm"), "m" => (n.trim(), "m"), "in" | "inch" | "\"" => (n.trim(), "in"), _ => (h, "") },
            None => (h, ""),
        };
        let low = name.to_lowercase();
        // what SolidWorks writes: $STATE@Fillet1, D1@Sketch1
        let (state, name) = if low.starts_with("$state@") || low.starts_with("$configuration@") { (true, &name[name.find('@').map_or(0, |i| i + 1)..]) } else { (false, name) };
        let low = name.to_lowercase();
        let step = || self.steps.iter().find(|s| s.name == name).or_else(|| self.steps.iter().find(|s| s.name.to_lowercase() == low)).map(|s| Head::Is(Col::Step(s.id), ""));
        if state { return step().unwrap_or(Head::Left); }
        let known = |n: &str| self.named(n).map(|_| n.to_string()).or_else(|| { let l = n.to_lowercase(); self.params.iter().map(|p| p.id.clone()).chain(self.sizes_free()).chain(self.cols().into_iter().filter_map(|c| if let Col::Num(n) = c { Some(n) } else { None })).find(|p| p.to_lowercase() == l) });
        let under = name.split_whitespace().collect::<Vec<_>>().join("_");
        if let Some(n) = known(name).or_else(|| known(&under)).or_else(|| known(name.split('@').next().unwrap_or(""))) { return Head::Is(Col::Num(n), unit); }
        if matches!(&low[..], "material" | "$library:material" | "$material") { return Head::Is(Col::Material, ""); }
        if let Some(s) = step() { return s; }
        if low.is_empty() || result(&low) { return Head::Left; }
        if good_name(&under).is_ok() { Head::New(under, unit) } else { Head::Left }
    }

    /// Takes a table over: rows that are there by their name change, others are new, and nothing is taken away. Either all of it works, or nothing changes.
    pub fn take_sizes(&mut self, text: &str) -> Result<Took, Said> {
        let (mut rows, by) = cells(text);
        if rows.is_empty() { return Err(say!("There is no table in it")); }
        let comma = commas(&rows, by);
        let had = self.cols();
        let counts = |c: &str| evaluate(&figure(c, comma), &|_| None).is_ok();
        // the first row are headings if they can't be numbers, or mean something here
        let first = &rows[0];
        let heads: Vec<Head> = first.iter().skip(1).map(|h| self.heading(h)).collect();
        let titled = match &heads[..] { [] => matches!(first[0].to_lowercase().as_str(), "name" | "size" | "variant" | "configuration"), l => l.iter().any(|h| matches!(h, Head::Is(..))) || !first.iter().skip(1).any(|c| counts(c) || said(c).is_some()) };
        let heads = if titled { rows.remove(0); heads } else {
            let wide = rows.iter().map(Vec::len).max().unwrap_or(0).saturating_sub(1);
            if wide > had.len() { return Err(if had.is_empty() { say!("The first row has to say what the columns are: names of numbers, steps or Material") } else { say!("There is only {n} column here, but {wide} in the table, and no headings|There are only {n} columns here, but {wide} in the table, and no headings", n = had.len()) }); }
            had.iter().take(wide).map(|c| Head::Is(c.clone(), "")).collect()
        };
        if rows.is_empty() { return Err(say!("The table has headings, but no sizes below them")); }
        if rows.len() > MOST { return Err(say!("This table has {} rows. More than {MOST} sizes are too many for one part", rows.len())); }
        let mut names = BTreeSet::new();
        for (i, r) in rows.iter().enumerate() { if r[0].is_empty() { return Err(say!("Row {} of the table has no name in its first column", i + 1)); } if !names.insert(r[0].clone()) { return Err(say!("Two rows of the table are called {}", r[0])); } }

        let (mut p, mut took) = (self.clone(), Took::default());
        let title = |k: usize| if titled { cells(text).0[0].get(k + 1).cloned().unwrap_or_default() } else { had.get(k).map_or(String::new(), |c| self.col_name(c)) };
        let mut cols: Vec<Option<(Col, &str)>> = vec![];
        for (k, h) in heads.into_iter().enumerate() {
            let c = match h {
                Head::Is(c, unit) => Some((c, unit)),
                Head::Left => None,
                // a column full of words is a remark
                Head::New(n, unit) => if let Some(v) = rows.iter().filter_map(|r| r.get(k + 1)).find(|c| !c.is_empty()).filter(|_| rows.iter().filter_map(|r| r.get(k + 1)).all(|c| c.is_empty() || counts(c))) {
                    p.params.push(crate::part::Param { id: n.clone(), v: Num(figure(v, comma)), note: String::new() });
                    took.made.push(n.clone());
                    Some((Col::Num(n), unit))
                } else { None }
            };
            if let Some((c, _)) = &c && cols.iter().flatten().any(|o| o.0 == *c) { return Err(say!("Two columns of the table mean {}", p.col_name(c))); }
            if c.is_none() && !title(k).is_empty() && !result(&title(k).to_lowercase()) { took.left.push(title(k)); }
            cols.push(c);
        }

        // first all rows are there, then all columns, then the cells
        let fresh = p.variants.is_empty();
        let mut place = vec![];
        for r in &rows {
            let at = p.variants.iter().position(|q| q.name == r[0]).or_else(|| p.variants.iter().position(|q| q.name.to_lowercase() == r[0].to_lowercase()).filter(|i| !rows.iter().any(|o| o[0] == p.variants[*i].name)));
            place.push(match at {
                Some(i) => { took.changed += 1; i }
                None => { took.new += 1; if fresh { p.variants.push(Variant { name: r[0].clone(), ..Variant::default() }); } else { let i = p.add_variant(None); p.variants[i].name.clone_from(&r[0]); } p.variants.len() - 1 }
            });
        }
        for (c, _) in cols.iter().flatten() { match c { Col::Num(n) => p.size_by_row(n), Col::Step(s) => p.switch_by_row(*s), Col::Material => p.stuff_by_row() } }
        for (r, i) in rows.iter().zip(&place) {
            let was = self.row(*i).map(|p| p.values()).unwrap_or_default();
            for (k, (c, unit)) in cols.iter().enumerate().filter_map(|(k, c)| Some((k, c.as_ref()?))) {
                let Some(cell) = r.get(k + 1).filter(|c| !c.is_empty()) else { continue };
                match c {
                    Col::Num(n) => {
                        let mut t = figure(cell, comma);
                        if !unit.is_empty() && evaluate(&t, &|_| None).is_ok() && plain(&t) && !t.contains(|c: char| c.is_alphabetic()) { t += unit; }
                        // a sum that comes to the same stays a sum
                        if let (Ok(v), Some(w)) = (evaluate(&t, &|_| None), was.get(n)) && number(v) == number(w) { continue; }
                        p.variants[*i].v.insert(n.clone(), Num(if plain(&t) { evaluate(&t, &|_| None).map(number).map_err(|_| say!("{}, {n}: \"{cell}\" is no number", r[0]))? } else { t }));
                    }
                    Col::Step(s) => { let on = said(cell).ok_or_else(|| say!("{}, {}: write yes or no, not \"{cell}\"", r[0], p.col_name(c)))?; p.variants[*i].off.insert(*s, !on); }
                    Col::Material => { let m = stuff(cell).or_else(|| p.variants.iter().map(|q| material(&q.material)).find(|m| m.name.eq_ignore_ascii_case(cell))).ok_or_else(|| say!("{}: there is no material called \"{cell}\"", r[0]))?; p.variants[*i].material = m.id.into(); }
                }
            }
        }
        for i in &place {
            let q = p.row(*i).ok_or(say!("This row is not there any more"))?;
            let bad = q.values().bad;
            if let Some((n, why)) = cols.iter().flatten().find_map(|(c, _)| if let Col::Num(n) = c { bad.get(n).map(|w| (n, w)) } else { None }) { return Err(say!("{}, {n}: {why}", p.variants[*i].name)); }
        }
        // what is the same in all rows is shared again
        for (c, _) in cols.iter().flatten().filter(|(c, _)| !had.contains(c) || matches!(c, Col::Num(n) if !self.differs(n))) {
            let same = match c { Col::Num(n) => p.variants.iter().all(|q| q.v.get(n) == p.variants[0].v.get(n)), Col::Step(s) => p.variants.iter().all(|q| q.off.get(s) == p.variants[0].off.get(s)), Col::Material => p.variants.iter().all(|q| q.material == p.variants[0].material) };
            if same { p.col_alike(0, c)?; }
        }
        p.set_variant(p.variant.unwrap_or(0));
        *self = p;
        Ok(took)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{At, Param};
    use crate::steps::{Does, Simple};

    /// A block with a width and a length that have names, and a second one on it.
    fn block() -> (Part, u32) {
        let mut p = Part::new("Block");
        for (n, v) in [("wide", "60"), ("deep", "wide/2")] { p.params.push(Param { id: n.into(), v: v.into(), note: String::new() }); }
        p.add(Does::Simple(Simple { w: "wide".into(), l: "deep".into(), ..Simple::default() }));
        let s = p.add(Does::Simple(Simple::default()));
        p.step_mut(s).unwrap().name = "Boss".into();
        (p, s)
    }
    fn of(p: &Part, i: usize, n: &str) -> f64 { p.row(i).unwrap().values().get(n).unwrap() }

    #[test]
    fn a_pasted_table_becomes_the_rows() {
        let (mut p, boss) = block();
        let t = p.take_sizes("Name\twide\tBoss\tMaterial\nS\t40\tyes\tSteel\nM\t60\tno\tSteel\nL\t90,5\tno\tPETG\n");
        let steel = stuff("Steel").map(|m| m.id);
        assert_eq!(t, Ok(Took { new: 3, ..Took::default() }), "{steel:?}");
        assert_eq!(p.cols(), [Col::Num("wide".into()), Col::Num("deep".into()), Col::Step(boss), Col::Material]);
        assert_eq!((of(&p, 0, "wide"), of(&p, 2, "wide"), of(&p, 2, "deep")), (40.0, 90.5, 45.25));
        assert_eq!((p.off_in(0, boss), p.off_in(1, boss), p.stuff_in(2), p.variant), (false, true, "petg", Some(0)));
        assert!(!p.differs("deep") && p.step(boss).is_some_and(|s| !s.off));
        p.set_variant(2);
        assert!(p.step(boss).is_some_and(|s| s.off) && p.material == "petg");
        // the same again changes nothing, also what comes out of it
        let was = p.clone();
        for t in [tabs(&p.sizes_told()), csv(&p.sizes_told())] { assert_eq!(p.take_sizes(&t).unwrap().changed, 3); assert_eq!(p, was); }
        // one row changes, one is new, and the others stay
        assert_eq!(p.take_sizes("size,wide\nM,70\nXL,120").unwrap(), Took { new: 1, changed: 1, ..Took::default() });
        assert_eq!(((0..4).map(|i| of(&p, i, "wide")).collect::<Vec<_>>(), p.stuff_in(3)), (vec![40.0, 70.0, 90.5, 120.0], "petg"));
    }

    #[test]
    fn numbers_as_every_country_writes_them() {
        for (t, want) in [("n\twide\na\t1,5\nb\t2,25", [1.5, 2.25]), ("n;wide\na;1,5\nb;1.002,25", [1.5, 1002.25]), ("n,wide\na,\"1,002.5\"\nb,7", [1002.5, 7.0]), ("n,wide (in)\na,1\nb,0.5", [25.4, 12.7]), ("n\twide [cm]\r\na\t1\r\nb\t2 mm\r\n\r\n", [10.0, 2.0]), ("n,wide\na,1e1\nb,=3*4", [10.0, 12.0])] {
            let (mut p, _) = block();
            match p.take_sizes(t) { Ok(_) => assert_eq!([of(&p, 0, "wide"), of(&p, 1, "wide")], want, "{t}"), Err(e) => assert!(t.contains("1e1"), "{t}: {e:?}") }
        }
    }

    #[test]
    fn a_wrong_table_says_where_and_changes_nothing() {
        let (mut p, _) = block();
        p.add_variant(None);
        let was = p.clone();
        for (t, why) in [("", "no table"), ("name\twide", "no sizes below"), ("n\twide\na\tabc", "a, wide:"), ("n\tBoss\na\tmaybe", "yes or no"), ("n\tMaterial\na\tcheese", "cheese"), ("n\twide\na\t1\na\t2", "Two rows"), ("n\twide\tWIDE\na\t1\t2", "Two columns"), ("n\twide\n\t5", "no name"), ("a\t1\t2\t3\t4", "no headings"), ("n\twide\na\tdeep*2", "need each other")] {
            let e = p.take_sizes(t).expect_err(t);
            assert!(e.english().contains(why), "{t}: {e:?}");
            assert!(p == was, "{t} changed something");
        }
        // a remark is left out, a number that nobody knows is made
        let t = p.take_sizes("Name\twide\tDescription\trim\na\t5\tsmall one\t2\nb\t6\tlarge\t3").unwrap();
        assert_eq!((t.left, t.made), (vec!["Description".to_string()], vec!["rim".to_string()]));
        // without headings the columns are those of the table
        let mut q = block().0;
        q.take_sizes("M8\t8\t3\nM10\t10\t4").unwrap();
        assert_eq!((of(&q, 1, "wide"), of(&q, 1, "deep")), (10.0, 4.0));
    }

    #[test]
    fn a_design_table_of_solidworks() {
        let (mut p, boss) = block();
        p.take_sizes("\twide@Sketch1\t$STATE@Boss\t$COMMENT\nDefault\t10\tU\tx1\nLong\t20\tS\tx2").unwrap();
        assert_eq!((of(&p, 1, "wide"), p.off_in(0, boss), p.off_in(1, boss)), (20.0, false, true));
    }

    #[test]
    fn sizes_of_a_sketch_and_blocks_of_cells() {
        use crate::steps::{Drawing, On, Sketch};
        let (mut p, _) = block();
        let mut k = app_sketch::Sketch::new();
        let c = k.circle([0.0, 0.0], 5.0).unwrap();
        let d = k.tie(app_sketch::Ask::from(app_sketch::ConKind::Dia(c)).name("bore")).unwrap();
        let s = p.add(Does::Sketch(Sketch { on: On::Top, draw: Drawing(k), ..Sketch::default() }));
        assert_eq!(p.sizes_free(), ["bore"]);
        p.take_sizes("n\tBore\nM8\t8.4\nM10\t10.5").unwrap();
        assert!(p.sizes_free().is_empty() && p.cols().contains(&Col::Num("bore".into())));
        assert_eq!((of(&p, 0, "bore"), of(&p, 1, "bore"), p.values().get("bore")), (8.4, 10.5, Some(8.4)));
        // one cell, and a block that goes over the end
        p.set_text(&At::Row(1, "bore".into()), "wide/5").unwrap();
        assert_eq!((of(&p, 1, "bore"), p.values().get("bore")), (12.0, Some(8.4)));
        p.put_cells(1, &Col::Num("wide".into()), "70\t30\n80\t31\n90\t32\n").unwrap();
        assert_eq!((p.variants.len(), of(&p, 3, "wide"), of(&p, 3, "deep"), of(&p, 1, "bore"), of(&p, 0, "wide")), (4, 90.0, 32.0, 14.0, 60.0));
        assert!(p.put_cells(0, &Col::Num("bore".into()), "1\t2").unwrap_err().contains("only 1 from here"));
        // another name in the sketch takes the column along
        let was = p.row_names();
        p.step_mut(s).unwrap().sketch_mut().unwrap().set_name(d, Some("hole".into()));
        p.keep_named(&was);
        assert_eq!((of(&p, 0, "hole"), of(&p, 1, "hole"), p.cols().len()), (8.4, 14.0, 3));
        // all in one go is the same as one after another
        let all = p.sizes_worked();
        for i in 0..4 { for n in ["wide", "deep", "hole"] { assert_eq!(all[i].get(n), p.row(i).unwrap().values().get(n)); } }
        // and it is all still there in a file
        let mut j = crate::Project::default();
        j.items.push(crate::Item { id: 1, what: crate::What::Part(p.clone()) });
        let back = crate::Project::read(&j.write()).unwrap();
        assert_eq!(back.items[0].part().unwrap().variants, p.variants);
    }

    #[test]
    fn a_row_is_found_by_its_number_whatever_happens_to_others() {
        let (mut p, boss) = block();
        p.take_sizes("n\twide\na\t1\nb\t2\nc\t3").unwrap();
        assert_eq!((p.no_of(2), p.place_of(2)), (2, Some(2)));
        p.remove_variant(1);
        assert_eq!((p.place_of(1), p.place_of(2), p.no_of(1)), (None, Some(1), 2));
        let d = p.add_variant(None);
        assert!(p.no_of(d) > 2);
        p.move_variant(2, 0);
        assert_eq!((p.variants[0].name.as_str(), p.place_of(2), p.variant), ("Variant 3", Some(2), Some(1)));
        // the row in use follows the part, and a step that goes takes its column along
        p.switch_by_row(boss);
        p.step_mut(boss).unwrap().off = true;
        p.keep_row();
        assert!(p.off_in(1, boss) && !p.off_in(0, boss));
        p.remove(&[boss]);
        assert!(!p.cols().contains(&Col::Step(boss)) && p.variants.iter().all(|q| q.off.is_empty()));
        // and once more the same as before in all of them
        p.set_text(&At::Row(0, "wide".into()), "9").unwrap();
        p.col_alike(0, &Col::Num("wide".into())).unwrap();
        assert!((0..3).all(|i| of(&p, i, "wide") == 9.0) && !p.differs("wide"));
    }
}
