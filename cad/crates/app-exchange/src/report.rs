//! What became of a file, step by step, in plain words.
use ecad_say::{Said, code, say};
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
    /// For a file that has shapes and no steps: how many surfaces stand beside the solids.
    pub plain: Option<usize>,
}

impl Report {
    pub fn add(&mut self, name: &str, how: How) { self.steps.push(Line { name: name.into(), how, part: None }); }
    pub fn count(&self, f: impl Fn(&How) -> bool) -> usize { self.steps.iter().filter(|s| f(&s.how)).count() }
    /// One sentence for the user.
    pub fn short(&self) -> String {
        if let Some(n) = self.designs { return self.of_whole(n); }
        if let Some(n) = self.plain { return self.of_plain(n); }
        let same = self.count(|h| matches!(h, How::Same | How::Unsure | How::Partly(_)));
        let behind = self.count(|h| *h == How::Behind);
        let piece = self.count(|h| matches!(h, How::Piece(_)));
        let (unsure, solid, lost) = (self.count(|h| *h == How::Unsure), self.count(|h| matches!(h, How::Solid(_))), self.count(|h| matches!(h, How::Lost(_))));
        let all = solid + piece + lost + behind == 0;
        let mut l = vec![match (same, unsure) {
            (0, _) => say!("No step can be edited"),
            (n, 0) if all && n > 1 => say!("All {n} steps can be edited"),
            (n, 0) => say!("{n} step can be edited|{n} steps can be edited"),
            (n, u) if all && n > 1 => say!("All {n} steps can be edited ({u} of them could not be checked)"),
            (n, u) => say!("{n} step can be edited ({u} of them could not be checked)|{n} steps can be edited ({u} of them could not be checked)"),
        }];
        if piece > 0 { l.push(say!("{piece} came over as an exact piece|{piece} came over as exact pieces")); }
        if solid > 0 { l.push(say!("{solid} came over as an exact solid|{solid} came over as exact solids")); }
        if behind > 0 { l.push(say!("{behind} is only to look at, because an exact solid took over after it|{behind} are only to look at, because an exact solid took over after them")); }
        if lost > 0 { l.push(say!("{lost} is missing|{lost} are missing")); }
        let end = match self.solids { _ if !self.exact => say!("Not every solid is the same as in the file."), 0 => say!("There is no solid in this file."), 1 => say!("The solid is the same as in the file."), n => say!("All {n} solids are the same as in the file.") };
        Said::join(l, ", ").then(end, ". ").into()
    }
    /// The same for a file with nothing but shapes.
    fn of_plain(&self, sheets: usize) -> String {
        let (solids, open) = (say!("{n} solid came over|{n} solids came over", n = self.solids), say!("{n} open surface came over|{n} open surfaces came over", n = sheets));
        let what = match (self.solids, sheets) { (0, 0) => say!("Nothing came over"), (_, 0) => solids, (0, _) => open, _ => Said::join([solids, open], ", ") };
        what.then(if self.count(|h| matches!(h, How::Lost(_))) > 0 { say!("Something is missing.") } else { say!("This kind of file has no steps in it.") }, ". ").into()
    }
    /// The same for an assembly. Its first lines are its components, those after them the steps of its designs.
    fn of_whole(&self, designs: usize) -> String {
        let all: Vec<&Line> = self.steps.iter().filter(|l| l.part.is_none()).collect();
        let gone = all.iter().filter(|l| matches!(l.how, How::Lost(_))).count();
        let there = all.len() - gone;
        let older = all.iter().filter(|l| matches!(l.how, How::Partly(_))).count();
        let n = there;
        let mut l = vec![match (there, gone) { (1, 0) => say!("The only component stands in its place"), (2, 0) => say!("Both components stand in their places"), (_, 0) => say!("All {n} components stand in their places"), (_, g) => say!("{n} of {all} components stand in their places", all = n + g) }];
        if older > 0 { l.push(say!("{older} of them in an earlier shape")); }
        let s = Said::join(l, ", ");
        match designs { 0 => s + Said::same("."), 1 => s.then(say!("The design it is made of is a part of its own on the Home page, with its steps."), ". "), n => s.then(say!("The {n} designs it is made of are parts of their own on the Home page, with their steps."), ". ") }.into()
    }
}
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.short())?;
        for l in &self.steps {
            let (mark, why) = match &l.how { How::Same => ("same", ""), How::Unsure => (code("not checked"), ""), How::Partly(w) => ("partly", &**w), How::Solid(w) => (code("as a solid"), &**w), How::Piece(w) => (code("as a piece"), &**w), How::Behind => (code("behind a solid"), ""), How::Left(w) => (code("left out"), &**w), How::Lost(w) => ("missing", &**w) };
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
