//! What became of a file, step by step, in plain words.
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// The same here, and it can be edited. Steps with a solid were held against the stored one.
    Same,
    /// It is there and can be edited, but the file has no solid to hold it against.
    Unsure,
    /// Something small about it is missing.
    Partly(String),
    /// The exact solid stands in for it.
    Solid(String),
    /// What it changed is there as an exact piece. The steps before it can be edited.
    Piece(String),
    /// It is there, but an exact solid after it holds the shape: a change to it is not seen.
    Behind,
    /// Not taken over, because it changes nothing here.
    Left(String),
    /// It could not be taken over, and the file has no solid for it.
    Lost(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line { pub name: String, pub how: How, /** The design it belongs to, if there are several. */ pub part: Option<String> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub steps: Vec<Line>,
    pub notes: Vec<String>,
    pub solids: usize,
    /// The solids of the part are those of the file.
    pub exact: bool,
    /// For an assembly: how many of its designs came along as parts of their own.
    pub designs: Option<usize>,
}

impl Report {
    pub fn add(&mut self, name: &str, how: How) { self.steps.push(Line { name: name.into(), how, part: None }); }
    pub fn count(&self, f: impl Fn(&How) -> bool) -> usize { self.steps.iter().filter(|s| f(&s.how)).count() }
    /// One sentence for the user.
    pub fn short(&self) -> String {
        if let Some(n) = self.designs { return self.of_whole(n); }
        let same = self.count(|h| matches!(h, How::Same | How::Unsure | How::Partly(_)));
        let behind = self.count(|h| *h == How::Behind);
        let piece = self.count(|h| matches!(h, How::Piece(_)));
        let (unsure, solid, lost) = (self.count(|h| *h == How::Unsure), self.count(|h| matches!(h, How::Solid(_))), self.count(|h| matches!(h, How::Lost(_))));
        let s = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
        let mut steps = format!("{}{} can be edited", if solid + piece + lost + behind == 0 && same > 0 { "All " } else { "" }, if same == 0 { "No step".into() } else { s(same, "step") });
        if unsure > 0 { steps += &format!(" ({unsure} of them could not be checked)"); }
        if piece > 0 { steps += &format!(", {piece} came over as {}", if piece == 1 { "an exact piece" } else { "exact pieces" }); }
        if solid > 0 { steps += &format!(", {solid} came over as {}", if solid == 1 { "an exact solid" } else { "exact solids" }); }
        if behind > 0 { steps += &format!(", {behind} {} only to look at, because an exact solid took over after {}", if behind == 1 { "is" } else { "are" }, if behind == 1 { "it" } else { "them" }); }
        if lost > 0 { steps += &format!(", {lost} {} missing", if lost == 1 { "is" } else { "are" }); }
        format!("{steps}. {}", if self.exact { format!("{} the same as in the file.", if self.solids == 1 { "The solid is".into() } else { format!("All {} solids are", self.solids) }) } else { "Not every solid is the same as in the file.".into() })
    }
    /// The same for an assembly. Its first lines are its components, those after them the steps of its designs.
    fn of_whole(&self, designs: usize) -> String {
        let all: Vec<&Line> = self.steps.iter().filter(|l| l.part.is_none()).collect();
        let gone = all.iter().filter(|l| matches!(l.how, How::Lost(_))).count();
        let there = all.len() - gone;
        let older = all.iter().filter(|l| matches!(l.how, How::Partly(_))).count();
        let mut s = match (there, gone) { (1, 0) => "The only component stands in its place".to_string(), (2, 0) => "Both components stand in their places".into(), (n, 0) => format!("All {n} components stand in their places"), (n, g) => format!("{n} of {} components stand in their places", n + g) };
        if older > 0 { s += &format!(", {older} of them in an earlier shape"); }
        s += match designs { 0 => String::new(), 1 => ". The design it is made of is a part of its own on the Home page, with its steps".into(), n => format!(". The {n} designs it is made of are parts of their own on the Home page, with their steps") }.as_str();
        s + "."
    }
}
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.short())?;
        for l in &self.steps {
            let (mark, why) = match &l.how { How::Same => ("same", ""), How::Unsure => ("not checked", ""), How::Partly(w) => ("partly", &**w), How::Solid(w) => ("as a solid", &**w), How::Piece(w) => ("as a piece", &**w), How::Behind => ("behind a solid", ""), How::Left(w) => ("left out", &**w), How::Lost(w) => ("missing", &**w) };
            let name = l.part.as_ref().map_or_else(|| l.name.clone(), |p| format!("{p}: {}", l.name));
            writeln!(f, "  {name:<24} {mark:<12} {why}")?;
        }
        for n in &self.notes { writeln!(f, "  {n}")?; }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_what_is_not_sure() {
        let mut r = Report { solids: 1, exact: true, ..Report::default() };
        r.add("a", How::Same);
        r.add("b", How::Partly(String::new()));
        assert_eq!(r.short(), "All 2 steps can be edited. The solid is the same as in the file.");
        r.add("c", How::Unsure);
        r.add("d", How::Solid(String::new()));
        r.add("e", How::Lost(String::new()));
        r.exact = false;
        assert_eq!(r.short(), "3 steps can be edited (1 of them could not be checked), 1 came over as an exact solid, 1 is missing. Not every solid is the same as in the file.");
    }
}
