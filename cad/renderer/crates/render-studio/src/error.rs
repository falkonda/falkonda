/* SPDX-License-Identifier: Apache-2.0 */

//! What can go wrong, as a value.

use std::fmt;

/// Why something was refused or could not be drawn. The text of `Display` is written for the user of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A shape has no triangles.
    Empty,
    /// A number that is not finite, out of its range, or a list whose length does not fit. Says which.
    Number(String),
    /// Something that is not, or no longer, in the scene. Says what.
    Unknown(&'static str),
    /// A material that bodies still have cannot be removed.
    InUse,
    /// A file could not be read or written.
    File(String),
    /// The renderer cannot draw this scene. Nothing is drawn instead.
    Unsupported(String),
    /// The picture was cancelled before there was anything to see.
    Cancelled,
    /// A fault in the renderer itself. It goes on with the next scene that it is given.
    Internal(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Empty => f.write_str("the shape has no triangles"),
            Error::Number(what) | Error::File(what) => f.write_str(what),
            Error::Unknown(what) => write!(f, "there is no such {what} in the scene"),
            Error::InUse => f.write_str("a body still has this material"),
            Error::Unsupported(what) => write!(f, "the renderer cannot draw this: {what}"),
            Error::Cancelled => f.write_str("the picture was cancelled"),
            Error::Internal(what) => write!(f, "fault in the renderer: {what}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Refuses numbers that are not finite or not within `from..=to`.
pub(crate) fn within(what: &str, value: f64, from: f64, to: f64) -> Result<()> {
    if value >= from && value <= to {
        return Ok(());
    }
    Err(Error::Number(if !value.is_finite() {
        format!("{what} is not a number")
    } else if to >= LARGE {
        format!("{what} is {value}, but must be at least {from}")
    } else {
        format!("{what} is {value}, but must lie between {from} and {to}")
    }))
}

/// Lengths, places and strengths beyond this are mistakes; the renderer calculates with 32 bits.
pub(crate) const LARGE: f64 = 1e12;

pub(crate) fn finite(what: &str, values: &[f64]) -> Result<()> {
    values.iter().try_for_each(|value| within(what, *value, -LARGE, LARGE)).map_err(|error| match error {
        Error::Number(text) if text.contains("between") => Error::Number(format!("{what} is too far away or too large")),
        error => error,
    })
}

/// Three numbers of a colour: 0 or more, `most` at most.
pub(crate) fn color(what: &str, color: [f64; 3], most: f64) -> Result<()> {
    color.iter().try_for_each(|value| within(what, *value, 0.0, most))
}
