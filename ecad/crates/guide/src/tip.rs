//! One thing to tell the person about their design.

use ecad_board::Layer;
use ecad_geom::Pt;
use ecad_say::Said;
use ecad_sexpr::NodeId;
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    /// The board would not work, or could not be made.
    Problem,
    /// It would be better otherwise.
    Advice,
    /// It is well done, and why.
    Good,
}

/// How sure one can be of what a tip says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Basis {
    /// Follows from the design itself.
    Fact,
    /// Worked out from its measures.
    Calculated,
    /// Asked for by a standard or a manufacturer.
    Standard,
    RuleOfThumb,
}

/// A place that a tip points out.
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    /// Of a board.
    pub layer: Option<Layer>,
    pub shape: Shape,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Shape {
    Point(Pt),
    Line(Vec<Pt>),
    /// The corners of an area.
    Area(Vec<Pt>),
}

impl Mark {
    pub fn point(at: Pt) -> Mark {
        Mark { layer: None, shape: Shape::Point(at) }
    }

    pub fn line(points: Vec<Pt>) -> Mark {
        Mark { layer: None, shape: Shape::Line(points) }
    }

    pub fn on(self, layer: Layer) -> Mark {
        Mark { layer: Some(layer), ..self }
    }
}

type OnBoard = dyn Fn(&mut ecad_board::Edit) -> Result<(), ecad_board::EditError> + Send + Sync;
type OnPage =
    dyn Fn(&mut ecad_schematic::Edit) -> Result<(), ecad_schematic::EditError> + Send + Sync;

/// What a fix does. It is made inside one edit, so one undo takes it back.
#[derive(Clone)]
pub enum Change {
    Board(Arc<OnBoard>),
    /// On a page of the schematic, by its place in [`ecad_schematic::Design::pages`].
    Page(usize, Arc<OnPage>),
}

/// Something that would settle a tip with one click.
#[derive(Clone)]
pub struct Fix {
    /// What the button says, such as "Mark as unused".
    pub label: Said,
    pub change: Change,
    /// What it would draw, to be shown before.
    pub ghost: Vec<Mark>,
}

impl Fix {
    pub fn board(
        label: impl Into<Said>,
        change: impl Fn(&mut ecad_board::Edit) -> Result<(), ecad_board::EditError>
        + Send
        + Sync
        + 'static,
    ) -> Fix {
        Fix { label: label.into(), change: Change::Board(Arc::new(change)), ghost: Vec::new() }
    }

    pub fn page(
        label: impl Into<Said>,
        page: usize,
        change: impl Fn(&mut ecad_schematic::Edit) -> Result<(), ecad_schematic::EditError>
        + Send
        + Sync
        + 'static,
    ) -> Fix {
        let change = Change::Page(page, Arc::new(change));
        Fix { label: label.into(), change, ghost: Vec::new() }
    }

    pub fn with_ghost(self, ghost: Vec<Mark>) -> Fix {
        Fix { ghost, ..self }
    }
}

impl fmt::Debug for Fix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fix").field("label", &self.label).field("ghost", &self.ghost).finish()
    }
}

#[derive(Clone, Debug)]
pub struct Tip {
    /// The kind, such as `open-pin`. It stays the same over versions, so that a person can turn
    /// a kind off for good.
    pub key: &'static str,
    pub level: Level,
    /// At most about 45 letters.
    pub title: Said,
    /// One or two plain sentences, with the numbers in them.
    pub says: Said,
    /// The first of these sentences, without its full stop, if it can stand alone.
    pub brief: Option<Said>,
    pub basis: Basis,
    /// The id of the lesson that explains it.
    pub lesson: Option<&'static str>,
    /// What it is about, on the board or on the page of `sheet`.
    pub nodes: Vec<NodeId>,
    /// Of a schematic. `None` for a board.
    pub sheet: Option<usize>,
    pub marks: Vec<Mark>,
    /// Where to look, if that is a place of its own and not just the nodes.
    pub at: Option<Pt>,
    pub fix: Option<Fix>,
    /// Settles this one and all like it at the same part.
    pub fix_all: Option<Fix>,
    /// A plug that would settle it.
    pub plug: Option<Plug>,
    /// A supply that would settle it: what is there and what it has to make, in volts.
    pub supply: Option<(f64, f64)>,
}

/// Plugs that bring pins of a chip out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plug {
    /// The motors of a driver, each on a plug of its own, and what steers them.
    Motors,
    /// All pins that are open, so many.
    Pins(usize),
    /// What puts a program into a processor.
    Program,
}

impl Tip {
    pub fn new(key: &'static str, level: Level, title: impl Into<Said>) -> Tip {
        Tip {
            key,
            level,
            title: title.into(),
            says: Said::default(),
            brief: None,
            basis: Basis::Fact,
            lesson: None,
            nodes: Vec::new(),
            sheet: None,
            marks: Vec::new(),
            at: None,
            fix: None,
            fix_all: None,
            plug: None,
            supply: None,
        }
    }

    pub fn says(self, says: impl Into<Said>) -> Tip {
        Tip { says: says.into(), ..self }
    }

    /// The same in two parts: what is so, without its full stop, and what follows.
    pub fn says_first(self, first: Said, rest: Said) -> Tip {
        Tip { says: first.clone().then(rest, ". "), brief: Some(first), ..self }
    }

    pub fn basis(self, basis: Basis) -> Tip {
        Tip { basis, ..self }
    }

    pub fn lesson(self, id: &'static str) -> Tip {
        Tip { lesson: Some(id), ..self }
    }

    pub fn about(self, nodes: impl IntoIterator<Item = NodeId>) -> Tip {
        Tip { nodes: nodes.into_iter().collect(), ..self }
    }

    pub fn on_sheet(self, sheet: usize) -> Tip {
        Tip { sheet: Some(sheet), ..self }
    }

    pub fn at(self, at: Pt) -> Tip {
        Tip { at: Some(at), ..self }
    }

    pub fn marks(self, marks: Vec<Mark>) -> Tip {
        Tip { marks, ..self }
    }

    pub fn fix(self, fix: Fix) -> Tip {
        Tip { fix: Some(fix), ..self }
    }
}
