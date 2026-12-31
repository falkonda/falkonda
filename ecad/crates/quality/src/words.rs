//! What is wrong, in sentences for people, and all numbers with their names for tables.

use crate::{Fault, Quality, SHORT, TOGETHER};
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};

impl Quality {
    pub(crate) fn find_faults(&self, board: &Board, advisor: &Advisor) -> Vec<(Fault, String)> {
        let name = |n: NetId| board.nets[n.0 as usize].trim_start_matches('/');
        let part = |i: u32| board.footprints[i as usize].reference();
        let mut out = Vec::new();
        for s in &self.supplies {
            if s.is_too_warm() {
                out.push((Fault::TooWarm, format!("{} has tracks that get {:.0} °C warmer than the board with {:.2} A", name(s.net), s.warmer, s.amps)));
            }
            if let Some(v) = s.volts.filter(|_| s.loses_too_much()) {
                out.push((Fault::LosesVolts, format!("{} loses {:.2} V of {v} V on the way with {:.2} A", name(s.net), s.lost, s.amps)));
            }
        }
        for &(net, harm) in self.fast.iter().filter(|f| f.1 >= 1.0) {
            let says = advisor.troubles(net).into_iter().next().map_or(String::new(), |t| t.title.trim_end_matches('.').to_owned());
            out.push((Fault::WayBack, format!("{}: {says} ({harm:.1} times what it bears)", name(net))));
        }
        for &net in &self.wrong {
            out.push((Fault::Length, format!("{} is not as long as it should be", name(net))));
        }
        for l in self.loops.iter().filter(|l| l.is_spoiled()) {
            let (chip, capacitor) = (part(l.pin.part), part(l.capacitor.part));
            let (way, ground) = (l.way.unwrap_or(0.0), l.to_ground.unwrap_or(0.0));
            let says = format!("the current of {chip} goes {way:.1} mm to {capacitor} and {ground:.1} mm on to ground, the nearest capacitor is {:.1} mm away", l.straight);
            out.push((Fault::Capacitor, says));
        }
        out.extend(self.noisy.iter().map(|n| (Fault::Noise, n.clone())));
        for p in self.pairs.iter().filter(|p| p.is_fast && p.length >= SHORT && p.together < TOGETHER * p.length) {
            out.push((Fault::PairApart, format!("{} and {} lie side by side for {:.0} % of their way", name(p.nets[0]), name(p.nets[1]), 100.0 * p.together / p.length)));
        }
        out
    }

    /// All numbers that can be added up over boards.
    pub fn numbers(&self) -> Vec<(&'static str, f64)> {
        let sum = |all: &mut dyn Iterator<Item = f64>| all.sum::<f64>();
        let joined = || self.loops.iter().filter(|l| l.way.is_some() && l.to_ground.is_some());
        let count = |f: Fault| self.count(f) as f64;
        vec![
            ("supplies", self.supplies.len() as f64),
            ("supplies too thin (warm)", count(Fault::TooWarm)),
            ("supplies that lose over 5 %", count(Fault::LosesVolts)),
            ("volts lost, all supplies", sum(&mut self.supplies.iter().map(|s| s.lost))),
            ("fast signals", self.fast.len() as f64),
            ("fast signals with a bad way back", count(Fault::WayBack)),
            ("vias in fast signals", self.fast_vias as f64),
            ("pairs", self.pairs.len() as f64),
            ("mm of pairs", sum(&mut self.pairs.iter().map(|p| p.length))),
            ("mm of pairs side by side", sum(&mut self.pairs.iter().map(|p| p.together))),
            ("fast pairs far apart", count(Fault::PairApart)),
            ("lengths asked for", self.lengths as f64),
            ("lengths that are wrong", self.wrong.len() as f64),
            ("groups of lines", self.groups.len() as f64),
            ("mm of groups", sum(&mut self.groups.iter().map(|g| g.length))),
            ("mm of groups side by side", sum(&mut self.groups.iter().map(|g| g.together))),
            ("supply pins with a capacitor", self.loops.len() as f64),
            ("loops spoiled by tracks", count(Fault::Capacitor)),
            ("mm from pins to capacitors", sum(&mut joined().map(|l| l.way.unwrap_or(0.0)))),
            ("mm of that straight on", sum(&mut joined().map(|l| l.straight))),
            ("mm from capacitors to ground", sum(&mut joined().map(|l| l.to_ground.unwrap_or(0.0)))),
            ("weak signals disturbed", count(Fault::Noise)),
            ("vias", self.vias as f64),
            ("connections", self.connections as f64),
        ]
    }
}
