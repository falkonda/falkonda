//! Sizes, signs and notes: what they say and what of the part they are taken from.

use crate::fits::fit;
use crate::refs::Ref;
use crate::sheet::{SizeId, ViewId};
use ecad_say::{Said, word};
use kern_math::Vec2;

/// In which direction of the view a distance is measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Along {
    /// The shortest way between both.
    #[default]
    Straight,
    /// From left to right on the paper.
    Across,
    /// From bottom to top on the paper.
    Up,
}

/// What a tolerance of form or place is about, by its sign in ISO 1101.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form { Straight, Flat, Round, Cylinder, Line, Surface, Angle, Square, Parallel, Position, Coaxial, Symmetric, Runout, FullRunout }

/// Whether a surface has to be machined, after ISO 21920.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Machined { #[default] Yes, Any, No }

/// What is said about the part.
#[derive(Clone, Debug, PartialEq)]
pub enum Measure {
    /// How far two things are apart: points, edges, axes and flat faces. One straight edge twice gives its length.
    Distance { a: Ref, b: Ref, along: Along },
    /// The same, written at the end of one line, counted from a common zero.
    Coordinate { of: Ref, zero: Ref, along: Along },
    /// A round face or edge. Seen along its axis it gets a line to its rim, from the side it is measured across.
    Diameter { of: Ref },
    Radius { of: Ref },
    /// Between two straight edges or flat faces seen from the side.
    Angle { a: Ref, b: Ref },
    /// How long an arc is.
    Arc { of: Ref },
    /// An edge that was cut off.
    Chamfer { of: Ref },
    /// Everything about a hole: how many, how wide, how deep, its seat, its sink and its thread.
    Hole { of: Ref },
    /// The circle on which equal holes lie.
    Circle { of: Ref },
    /// The angle at which the first hole of a circle lies, counted from the horizontal line.
    Turn { of: Ref },
    /// A tolerance of form or place in its frame. `to` are the letters of the datums.
    Frame { of: Ref, form: Form, value: f64, /** The zone is round. */ round: bool, /** Ⓜ: more room when the hole is larger. */ most: bool, to: Vec<char> },
    /// A face others are measured from.
    Datum { of: Ref, letter: char },
    /// How rough a surface may be, as Ra in thousandths of a millimetre.
    Finish { of: Ref, ra: f64, machined: Machined },
    /// Words. Without a place on the part they stand free on the sheet.
    Note { of: Option<Ref>, text: String },
}

/// How far a size may be off.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Tolerance {
    /// What the sheet says for all sizes.
    #[default]
    None,
    /// A fit of ISO 286 such as `H7`, and if wanted what it allows in millimetres.
    Fit { code: String, limits: bool },
    /// As much up as down.
    Both(f64),
    /// Up and down by themselves; a value below zero is a smaller size.
    Limits { up: f64, lo: f64 },
    /// The largest and the smallest size themselves, instead of one with limits.
    Range { up: f64, lo: f64 },
    /// In a frame: exact, with a tolerance of place that says the rest.
    Exact,
    /// In brackets: it follows from other sizes.
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub id: SizeId,
    pub view: ViewId,
    pub what: Measure,
    pub tolerance: Tolerance,
    /// Written before and after the number.
    pub before: String,
    pub after: String,
    /// It also stands for all that are equal, and says how many there are.
    pub all: bool,
    /// Where the middle of the text is, from the place on the part it belongs to, in millimetres of the paper. Without one the sheet
    /// finds a place each time it is drawn.
    pub at: Option<Vec2>,
    /// Somebody put it there, so it stays.
    pub held: bool,
    /// The letter of the change in which it got to say what it says now. As long as that is the last one it stands beside it in a triangle.
    pub changed: Option<String>,
    /// Decimals, where it has others than the sheet says.
    pub places: Option<u8>,
}

impl Form {
    pub const ALL: [Form; 14] = [Form::Straight, Form::Flat, Form::Round, Form::Cylinder, Form::Line, Form::Surface, Form::Angle, Form::Square, Form::Parallel, Form::Position, Form::Coaxial, Form::Symmetric, Form::Runout, Form::FullRunout];
    pub fn sign(self) -> char { ['⏤', '▱', '○', '⌭', '⌒', '⌓', '∠', '⟂', '∥', '⌖', '◎', '⌯', '↗', '⌰'][self as usize] }
    pub fn name(self) -> &'static str { [word!("Straightness"), word!("Flatness"), word!("Roundness"), word!("Cylindricity"), word!("Shape of a line"), word!("Shape of a surface"), word!("Angularity"), word!("Squareness"), word!("Parallelism"), word!("Position"), word!("Coaxiality"), word!("Symmetry"), word!("Runout"), word!("Total runout")][self as usize] }
    /// Whether it means anything without a datum.
    pub fn needs_datum(self) -> bool { !matches!(self, Form::Straight | Form::Flat | Form::Round | Form::Cylinder | Form::Line | Form::Surface) }
}

impl Tolerance {
    /// What it allows at a size, in millimetres up and down. Nothing if the sheet's own tolerance holds.
    pub fn limits(&self, d: f64) -> Result<Option<(f64, f64)>, Said> {
        Ok(match self {
            Tolerance::Fit { code, .. } => { let l = fit(code, d)?; Some((l.up, l.lo)) }
            Tolerance::Both(t) => Some((t.abs(), -t.abs())),
            Tolerance::Limits { up, lo } | Tolerance::Range { up, lo } => Some((up.max(*lo), up.min(*lo))),
            Tolerance::None | Tolerance::Exact | Tolerance::Info => None,
        })
    }
}

impl Measure {
    /// Everything on the part it is taken from.
    pub fn refs(&self) -> Vec<&Ref> {
        match self {
            Measure::Distance { a, b, .. } | Measure::Angle { a, b } => vec![a, b],
            Measure::Coordinate { of, zero, .. } => vec![of, zero],
            Measure::Diameter { of } | Measure::Radius { of } | Measure::Arc { of } | Measure::Chamfer { of } | Measure::Hole { of } | Measure::Circle { of } | Measure::Turn { of } | Measure::Frame { of, .. } | Measure::Datum { of, .. } | Measure::Finish { of, .. } => vec![of],
            Measure::Note { of, .. } => of.iter().collect(),
        }
    }
    pub(crate) fn refs_mut(&mut self) -> Vec<&mut Ref> {
        match self {
            Measure::Distance { a, b, .. } | Measure::Angle { a, b } => vec![a, b],
            Measure::Coordinate { of, zero, .. } => vec![of, zero],
            Measure::Diameter { of } | Measure::Radius { of } | Measure::Arc { of } | Measure::Chamfer { of } | Measure::Hole { of } | Measure::Circle { of } | Measure::Turn { of } | Measure::Frame { of, .. } | Measure::Datum { of, .. } | Measure::Finish { of, .. } => vec![of],
            Measure::Note { of, .. } => of.iter_mut().collect(),
        }
    }
    /// What it is called in a list.
    pub fn name(&self) -> &'static str {
        match self {
            Measure::Distance { .. } => word!("Distance"), Measure::Coordinate { .. } => word!("Coordinate"), Measure::Diameter { .. } => word!("Diameter"), Measure::Radius { .. } => word!("Radius"), Measure::Angle { .. } => word!("Angle"), Measure::Arc { .. } => word!("Arc length"),
            Measure::Chamfer { .. } => word!("Chamfer"), Measure::Hole { .. } => word!("Hole"), Measure::Circle { .. } => word!("Bolt circle"), Measure::Turn { .. } => word!("Angle of the bolt circle"), Measure::Frame { form, .. } => form.name(),
            Measure::Datum { .. } => word!("Reference face"), Measure::Finish { .. } => word!("Surface"), Measure::Note { .. } => word!("Note"),
        }
    }
}
