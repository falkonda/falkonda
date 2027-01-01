//! What is different between two boards or two schematics: in words that a person would use, and where.
//!
//! Things are matched by their ids and then by their names, never by their place in the file. What only looks
//! different, such as a part that moved on its page, is kept apart from what works differently.

mod board;
mod factory;
mod gist;
mod links;
mod pages;
mod rules;
mod state;

pub use board::{Same, boards, same};
pub use factory::{Beside, beside};
pub use pages::{designs, same_sheets};
pub use rules::rules;
pub use state::{Commit, State, What, between, commits, file_texts, git_texts, other_side};

use ecad_say::{Said, say, word};
use ecad_sexpr::NodeId;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    Sheets,
    Parts,
    Connections,
    Tracks,
    Copper,
    Edge,
    Build,
    Rules,
    Drawings,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Sheets,
        Kind::Parts,
        Kind::Connections,
        Kind::Tracks,
        Kind::Copper,
        Kind::Edge,
        Kind::Build,
        Kind::Rules,
        Kind::Drawings,
    ];

    pub fn name(self) -> Said {
        Said::known(match self {
            Kind::Sheets => word!("Sheets"),
            Kind::Parts => word!("Parts"),
            Kind::Connections => word!("Connections"),
            Kind::Tracks => word!("Tracks"),
            Kind::Copper => word!("Copper areas"),
            Kind::Edge => word!("Edge of the board"),
            Kind::Build => word!("Layers and build"),
            Kind::Rules => word!("Rules"),
            Kind::Drawings => word!("Texts and drawings"),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Did {
    Added,
    Removed,
    Changed,
}

/// Something in a file: which sheet of the design, which is 0 on a board, and the node on its page.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub sheet: usize,
    pub node: NodeId,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    pub kind: Kind,
    pub did: Did,
    /// What it is about, such as `R5` or a net. Parts with the same change are named together.
    pub name: Said,
    /// How many things that are.
    pub count: usize,
    /// What is different, in short sentences without a point.
    pub words: Said,
    /// It works as before and only looks different.
    pub only_looks: bool,
    pub old: Vec<Place>,
    pub new: Vec<Place>,
}

impl Change {
    fn new(kind: Kind, did: Did, name: Said, words: Said) -> Change {
        Change { kind, did, name, count: 1, words, only_looks: false, old: Vec::new(), new: Vec::new() }
    }

    fn at(mut self, old: Vec<Place>, new: Vec<Place>) -> Change {
        (self.old, self.new) = (old, new);
        self
    }

    fn looks(mut self) -> Change {
        self.only_looks = true;
        self
    }
}

/// In the order of the kinds, and by name in each. Parts with the same change become one.
fn sorted(mut all: Vec<Change>) -> Vec<Change> {
    by_name(&mut all);
    let mut out: Vec<(Change, Vec<String>)> = Vec::new();
    let mut known = HashMap::new();
    for c in all {
        if c.kind != Kind::Parts {
            out.push((c, Vec::new()));
            continue;
        }
        let at = *known.entry((c.did, c.words.clone(), c.only_looks)).or_insert(out.len());
        if at == out.len() {
            out.push((c.clone(), vec![c.name.english().to_owned()]));
        } else {
            let (first, names) = &mut out[at];
            first.count += 1;
            first.old.extend(c.old);
            first.new.extend(c.new);
            names.push(c.name.english().to_owned());
        }
    }
    for (c, names) in out.iter_mut().filter(|c| !c.1.is_empty()) {
        if names.len() > 1 {
            c.name = Said::join(ecad_table::runs(names).iter().map(|r| run(r)), ", ");
        }
    }
    out.into_iter().map(|c| c.0).collect()
}

/// `R1 to R4`, or one name.
fn run(names: &[String]) -> Said {
    match names {
        [first, .., last] => say!("{first} to {last}", first = as_name(first), last = as_name(last)),
        _ => names.first().map_or(Said::default(), |n| as_name(n)),
    }
}

fn by_name(all: &mut [Change]) {
    all.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| ecad_schematic::natural_order(a.name.english(), b.name.english())));
}

/// Changes from several places in the order of a list.
pub fn in_order(mut all: Vec<Change>) -> Vec<Change> {
    by_name(&mut all);
    all
}

/// `4 parts, 2 connections`: what there is, in short.
pub fn summary(all: &[Change]) -> Said {
    if all.is_empty() {
        return say!("No difference");
    }
    let count = |k: Kind| all.iter().filter(|c| c.kind == k).map(|c| c.count).sum::<usize>();
    let words = |k: Kind| match (k, count(k)) {
        (_, 0) => Said::default(),
        (Kind::Sheets, 1) => say!("1 sheet"),
        (Kind::Sheets, n) => say!("{n} sheets"),
        (Kind::Parts, 1) => say!("1 part"),
        (Kind::Parts, n) => say!("{n} parts"),
        (Kind::Connections, 1) => say!("1 connection"),
        (Kind::Connections, n) => say!("{n} connections"),
        (Kind::Tracks, 1) => say!("1 net with other tracks"),
        (Kind::Tracks, n) => say!("{n} nets with other tracks"),
        (Kind::Copper, 1) => say!("1 copper area"),
        (Kind::Copper, n) => say!("{n} copper areas"),
        (Kind::Edge, _) => say!("the edge"),
        (Kind::Build, _) => say!("the build"),
        (Kind::Rules, 1) => say!("1 rule"),
        (Kind::Rules, n) => say!("{n} rules"),
        (Kind::Drawings, 1) => say!("1 drawing"),
        (Kind::Drawings, n) => say!("{n} drawings"),
    };
    Said::join(Kind::ALL.into_iter().map(words), ", ")
}

/// `10k → 12k`, or what was put in or taken out.
fn turned(what: Said, old: &str, new: &str) -> Said {
    let (is_new, is_gone) = (old.is_empty(), new.is_empty());
    let (old, new) = (as_name(old), as_name(new));
    match (is_new, is_gone) {
        (true, _) => say!("{what} {new}, had none"),
        (_, true) => say!("{what} {old} taken out"),
        _ => say!("{what} {old} → {new}"),
    }
}

/// What a person or a file called something, which no language changes.
fn as_name(text: &str) -> Said {
    Said::name(text.to_owned())
}
