//! What is told of a stand-in: in what it differs, and what it can bear.

/// What a difference is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    /// The voltage that a transistor or diode bears.
    Across,
    /// The current that a transistor or diode carries.
    Through,
    /// The supply, or the input of a regulator.
    Supply,
    /// The voltage that a regulator or reference gives.
    Output,
    /// The current that a regulator gives, or a switch passes on.
    Gives,
    /// The voltage that surely switches it on, and the one that surely switches it off.
    Starts,
    Stops,
    /// The voltages that are surely read as 1 and as 0.
    High,
    Low,
    /// The voltage that it holds its divider at.
    Feedback,
    /// The voltage that it loses.
    Drop,
    /// The resistance when on.
    Resistance,
    /// What the other package, or other pins, mean.
    Pins,
    /// Anything else.
    Other,
}

/// How a stand-in compares in one thing.
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub topic: Topic,
    /// It can take or do less, or loses more. Else it is not the same, and may matter or not.
    pub is_less: bool,
    pub text: String,
}

impl Note {
    pub fn less(topic: Topic, text: impl Into<String>) -> Note {
        Note { topic, is_less: true, text: text.into() }
    }

    pub fn other(topic: Topic, text: impl Into<String>) -> Note {
        Note { topic, is_less: false, text: text.into() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// From where to where, as far as it is known.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Range {
    pub least: Option<f64>,
    pub most: Option<f64>,
}

/// What a part needs and bears by its data sheet or description, each by its topic.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Limits(Vec<(Topic, Range)>);

impl Limits {
    pub fn get(&self, topic: Topic) -> Option<Range> {
        self.0.iter().find(|l| l.0 == topic).map(|l| l.1)
    }

    pub fn most(&self, topic: Topic) -> Option<f64> {
        self.get(topic)?.most
    }

    pub fn least(&self, topic: Topic) -> Option<f64> {
        self.get(topic)?.least
    }

    /// The first that is told of a topic stays.
    pub(crate) fn add(&mut self, topic: Topic, least: Option<f64>, most: Option<f64>) {
        if least.or(most).is_some() && self.get(topic).is_none() {
            self.0.push((topic, Range { least, most }));
        }
    }
}

/// Why a part can't stand in.
#[derive(Clone, PartialEq, Debug)]
pub struct Refused {
    pub kind: Reason,
    /// As a part of a sentence: "it has no pin to switch it off".
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// No library has it.
    Missing,
    /// It is the same part, a drawing without a number, or no longer made.
    NoChoice,
    /// It does something else.
    Job,
    /// It gives another voltage, or holds less.
    Value,
    /// Its pins can't do what the circuit needs.
    Pins,
    /// Nobody tells enough about it.
    Unknown,
    /// It would not last on this board, or not work.
    Board,
}

impl Refused {
    pub fn new(kind: Reason, text: impl Into<String>) -> Refused {
        Refused { kind, text: text.into() }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}
