//! What is found, in plain words, for the window and the command.

use crate::budget::{Bus, Line, Share};
use crate::speed::Because;
use crate::supply::Feed;
use ecad_intent::{Duty, MemoryKind};

impl Share {
    /// What it is, as a heading of its own.
    pub fn name(self) -> &'static str {
        match self {
            Share::Half => "half a bit",
            Share::Moved => "read later",
            Share::Reader => "the chip that reads",
            Share::Sender => "the chip that sends",
            Share::Length => "length",
            Share::Echoes => "echoes",
            Share::Neighbours => "neighbours",
            Share::Reference => "reference",
            Share::Supply => "supply",
        }
    }
}

impl Line {
    /// The share of the board that takes the most.
    pub fn worst(&self) -> Option<(Share, f64)> {
        let of_board = |s: &&(Share, f64)| matches!(s.0, Share::Length | Share::Echoes | Share::Neighbours | Share::Reference | Share::Supply);
        self.shares.iter().filter(of_board).copied().min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// What it is and which way it goes. `name` gives the reference of a part.
    pub fn head(&self, name: impl Fn(u32) -> String) -> String {
        let what = match (self.lane, self.duty) {
            (Some(lane), _) => lane.to_string(),
            (None, Duty::Command) => "command".to_owned(),
            _ => String::new(),
        };
        let side = if self.is_late() { "before" } else { "after" };
        let with = if self.duty == Duty::Command { "clock" } else { "strobe" };
        let way = if self.is_read { "read from" } else { "to" };
        let chip = name(if self.is_read { self.from } else { self.to });
        let only = if self.is_extra { ", which counts only if parity is switched on" } else { "" };
        format!("{what}, {way} {chip}, {side} the {with}{only}")
    }

    /// The whole sum in one line.
    pub fn sum(&self) -> String {
        let each: Vec<String> = self.shares.iter().map(|(s, ps)| format!("{} {ps:+.0}", s.name())).collect();
        each.join(", ")
    }
}

impl Bus {
    /// Whether it runs with the lower supply.
    fn kind_name(&self) -> String {
        let low = if self.kind == MemoryKind::Ddr3 && self.volts < 1.45 { "L" } else { "" };
        format!("{}{low}", self.kind.name())
    }

    /// `part` gives the reference and the value of a part.
    pub fn head(&self, part: impl Fn(u32) -> (String, String)) -> String {
        let (memory, value) = part(self.memory);
        let with = self.controller.map_or(String::new(), |c| {
            let (name, value) = part(c);
            format!(" with {name} {value}")
        });
        format!("{memory} {value}{with}: {} at {:.0} Mbit/s, {:.2} V", self.kind_name(), self.speed.rate, self.volts)
    }

    /// Whether all is well, in one line.
    pub fn verdict(&self) -> String {
        if self.numbers.is_none() {
            return "no verdict".to_owned();
        }
        let bad = self.bad().count();
        let all = self.lines.len();
        match self.lines.iter().find(|l| !l.is_extra).map(Line::spare) {
            Some(least) if bad == 0 => format!("All {all} ways have time to spare, {least:.0} ps at least"),
            Some(_) => format!("{bad} of {all} ways have too little time"),
            None => "None of its lines goes all the way to the controller yet".to_owned(),
        }
    }

    /// Where the numbers come from, and what is taken for granted.
    pub fn about(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.push(match (&self.speed.because, self.speed.memory) {
            (Because::Memory(name), _) => format!("The speed comes from the part number {name}"),
            (Because::Controller(name), Some(own)) if own > self.speed.rate => {
                format!("The {name} can do no more. The memory could do {own:.0}")
            }
            (Because::Controller(name), _) => format!("The {name} can do no more"),
            (Because::Told, _) => "The speed is what you said".to_owned(),
            (Because::Usual, _) => "Neither part number tells the speed, so this is what is usual".to_owned(),
        });
        match &self.numbers {
            Some(n) => out.push(format!("What the memory asks for: {}, for {:.0} Mbit/s", n.from, n.column)),
            None => out.push("No public numbers are known here for that, so there is no verdict".to_owned()),
        }
        if self.numbers.is_some() {
            let tell = |feed: Option<Feed>| match feed {
                Some(f) => format!("{:.0} mV with {} capacitors", f.dip * 1e3, f.capacitors),
                None => "unknown, as no capacitor is on it".to_owned(),
            };
            out.push(format!("The supply gives way at the memory by {}, at the controller by {}", tell(self.feeds[1]), tell(self.feeds[0])));
        }
        if let Some((lane, late)) = self.to_level() {
            let side = if late > 0.0 { "after" } else { "before" };
            out.push(format!("The strobe of {lane} comes {:.0} ps {side} the clock, so switch on write levelling in the controller", late.abs()));
        }
        if self.controller.is_some() && !self.has_case {
            out.push("The board does not say how long the ways inside of the controller’s case are. If its maker lists them, give that list with --case".to_owned());
        }
        if self.controller.is_some() && self.known.is_none_or(|k| k.own.is_none()) {
            out.push("No numbers of its controller are known here, so it is taken to be as exact as the memory".to_owned());
        }
        out
    }
}
