//! Circuit simulation: the state at rest, sweeps, small signals and behaviour over time.
//!
//! The device equations and the numerical methods follow ngspice 42, so results agree with it.
//! [`Simulation`] runs the analyses.

use ecad_say::{Said, say};

mod devices;
mod dual;
mod engine;
mod live;
mod logic;
pub mod matrix;
mod random;
mod run;
mod state;

pub use live::Live;
pub use matrix::Complex;
pub use run::{Change, Probe, Progress, Results, Samples, Simulation};
pub use state::{Method, Options};

/// Why there are no results.
#[derive(Clone, PartialEq, Debug)]
pub enum Error {
    /// The netlist is wrong.
    Netlist(ecad_spice::Error),
    /// A sweep names something that is not a source, a resistor or `temp`.
    NoSuchSource(String),
    /// The analysis failed at the start.
    Failed(Failure),
    /// The analysis ended early. The results up to there are kept.
    Partly(Failure, Box<Results>),
}

/// Why an analysis ended early.
#[derive(Clone, PartialEq, Debug)]
pub enum Failure {
    /// The circuit does not say what this voltage or current should be.
    NoSolution(String),
    /// The equations were solved many times without coming to rest. What changed most in the end.
    NotSettled(String),
    /// No step in time was short enough, at this time.
    StepTooShort(f64),
    /// The caller stopped it.
    Stopped,
}

impl Failure {
    /// The same as it is written, for every language.
    pub fn said(&self) -> Said {
        match self {
            Failure::NoSolution(name) => {
                say!("nothing sets {name}: a node may have no path to ground, or sources may be in a loop")
            }
            Failure::NotSettled(name) if name.is_empty() => say!("no state at rest was found"),
            Failure::NotSettled(name) => say!("no state at rest was found, as {name} doesn't settle"),
            Failure::StepTooShort(time) => {
                say!("no solution was found after {} s, even with the shortest step", format!("{time:.6e}"))
            }
            Failure::Stopped => say!("stopped"),
        }
    }
}

impl Error {
    /// The same as it is written, for every language. What is wrong with a netlist stays as it is.
    pub fn said(&self) -> Said {
        match self {
            Error::Netlist(error) => Said::name(error.to_string()),
            Error::NoSuchSource(name) => say!("`{name}` cannot be swept: it is no source, resistor or `temp`"),
            Error::Failed(failure) | Error::Partly(failure, _) => failure.said(),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.said().english())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.said().english())
    }
}

impl std::error::Error for Error {}

impl From<ecad_spice::Error> for Error {
    fn from(error: ecad_spice::Error) -> Error {
        Error::Netlist(error)
    }
}
