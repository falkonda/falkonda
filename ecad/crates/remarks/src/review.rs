//! The list one goes through before a board is made: what no program can see. What our checks find is not in it.

use ecad_say::word;
use crate::{Half, Remarks, Seen, What};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum How {
    Good,
    Wrong,
    /// This design has no such thing.
    Skip,
    /// Not looked at after all.
    Open,
}

impl How {
    pub const ALL: [How; 4] = [How::Good, How::Wrong, How::Skip, How::Open];

    pub(crate) fn word(self) -> &'static str {
        match self {
            How::Good => "good",
            How::Wrong => "wrong",
            How::Skip => "skip",
            How::Open => "open",
        }
    }
}

/// How somebody found a point.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tick {
    pub how: How,
    pub by: String,
    pub time: String,
    pub text: String,
    /// The design has changed since.
    pub is_old: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Point {
    pub id: String,
    pub half: Half,
    pub text: String,
    /// Somebody added it to this design.
    pub is_own: bool,
    pub tick: Option<Tick>,
    /// Only a change of the board's shape or of where parts are makes a tick old.
    pub only_places: bool,
}

impl Point {
    /// Whether it needs nobody any more.
    pub fn is_settled(&self) -> bool {
        self.tick.as_ref().is_some_and(|t| t.how != How::Wrong && !t.is_old)
    }

    /// Whether somebody found it wrong, and nobody looked again.
    pub fn is_wrong(&self) -> bool {
        self.tick.as_ref().is_some_and(|t| t.how == How::Wrong)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Review {
    pub points: Vec<Point>,
}

/// An id that never changes, whether only shape and places count, and the words.
type Ready = (&'static str, bool, &'static str);

const SCHEMATIC: [Ready; 8] = [
    ("supplies", false, word!("Every chip gets the voltage that its data sheet asks for")),
    ("resets", false, word!("Reset, enable and boot pins have a clear level when the power comes")),
    ("plugs", false, word!("The pins of every plug fit the cable or board on the other side")),
    ("pins", false, word!("The pins of diodes, transistors and new parts are numbered as in their data sheets")),
    ("ratings", false, word!("Voltage, current and power of each part have room to spare")),
    ("touch", false, word!("What people touch or plug in is protected against static, short circuits and wrong polarity")),
    ("program", false, word!("The processor can be programmed, and there is a way to find faults")),
    ("buy", false, word!("Every part can be bought, and there is another one for those that may run out")),
];

const BOARD: [Ready; 10] = [
    ("size", true, word!("Size, corners and mounting holes fit the case")),
    ("reach", true, word!("Plugs, buttons and lights are where hands and cables reach them")),
    ("height", true, word!("Nothing stands higher than the case allows")),
    ("footprints", true, word!("Footprints of new parts were compared with their data sheets")),
    ("near", true, word!("Capacitors stand right at the supply pins of their chips")),
    ("wide", false, word!("Tracks and vias of the supplies are wide enough for their current")),
    ("ground", false, word!("The ground has no gaps below fast and sensitive signals")),
    ("heat", false, word!("What gets hot has copper or air, and nothing delicate stands beside it")),
    ("printed", false, word!("Pin 1, plus, and the name and version of the board can be read")),
    ("mains", false, word!("Mains voltage: somebody qualified has checked all distances")),
];

impl Remarks {
    /// All points, first those of the schematic, each with the last tick.
    pub fn review(&self, seen: &Seen) -> Review {
        let mut points = Vec::new();
        for (half, prefix, ready) in [(Half::Schematic, "schematic", &SCHEMATIC[..]), (Half::Board, "board", &BOARD[..])] {
            for (id, only_places, text) in ready {
                points.push((format!("{prefix}-{id}"), half, (*text).to_owned(), false, *only_places));
            }
            for e in &self.events {
                if let What::Point { half: h, text } = &e.what
                    && *h == half
                {
                    points.push((e.id.clone(), half, text.clone(), true, false));
                }
            }
        }
        let is_away = |id: &str| {
            let mut all = self.events.iter().rev();
            all.find_map(|e| match &e.what {
                What::Away { to, is_away } if to == id => Some(*is_away),
                _ => None,
            }) == Some(true)
        };
        let point = |(id, half, text, is_own, only_places): (String, Half, String, bool, bool)| {
            let last = self.events.iter().rev().find_map(|e| match &e.what {
                What::Tick { to, how, seen, text } if *to == id => Some((e, *how, seen, text)),
                _ => None,
            });
            let tick = last.filter(|l| l.1 != How::Open).map(|(e, how, was, text)| Tick {
                how,
                by: e.by.clone(),
                time: e.time.clone(),
                text: text.clone(),
                // What doesn't concern a design doesn't come with a change of it.
                is_old: how != How::Skip && seen.on(half, only_places).is_some_and(|now| now != *was),
            });
            Point { id, half, text, is_own, tick, only_places }
        };
        Review { points: points.into_iter().filter(|p| !is_away(&p.0)).map(point).collect() }
    }
}

impl Review {
    /// How many points need nobody any more.
    pub fn settled(&self) -> usize {
        self.points.iter().filter(|p| p.is_settled()).count()
    }

    pub fn is_begun(&self) -> bool {
        self.points.iter().any(|p| p.tick.is_some())
    }
}
