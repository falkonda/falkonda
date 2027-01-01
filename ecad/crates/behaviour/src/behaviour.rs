//! What one version of a board does, kept without the board.

use crate::Pace;
use ecad_advice::Advisor;
use ecad_bench::{Report, Settings, filled};
use ecad_board::{Board, NetId};
use ecad_channel::{Drive, Eyes, Step, steps};
use ecad_intent::Bus;
use ecad_rules::Rules;
use ecad_schematic::Design;
use ecad_shape::Places;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a receiver sees of a fast signal.
#[derive(Clone, PartialEq, Debug)]
pub struct Way {
    pub net: NetId,
    pub from: u32,
    pub to: u32,
    /// Such as `USB 2.0`.
    pub bus: &'static str,
    /// How high the eye is, and has to be if that is known, in volts.
    pub height: f64,
    pub limit: Option<f64>,
}

/// How the edge of a clock or of other plain logic arrives where it is the worst.
#[derive(Clone, PartialEq, Debug)]
pub struct Edge {
    pub net: NetId,
    pub from: u32,
    pub to: u32,
    /// How far it goes past its end, as a part of the step.
    pub over: f64,
    /// A receiver may count it twice, or gets more volts than it should.
    pub is_wild: bool,
}

pub struct Behaviour {
    /// Powered up, or why that can't be done.
    pub report: Result<Report, String>,
    pub ways: Vec<Way>,
    pub edges: Vec<Edge>,
    /// What blinks and swings by itself, or why that can't be said.
    pub pace: Result<Pace, String>,
    /// The names of parts, with their values, and of nets.
    pub(crate) parts: Vec<(String, String)>,
    pub(crate) nets: Vec<String>,
}

impl Behaviour {
    /// Powers a board up and looks at its fast signals. `design` is its schematic, if there is one, and `None` comes
    /// back if somebody sets `stop` meanwhile.
    pub fn of(board: Board, design: Option<&Design>, settings: &Settings, stop: &AtomicBool) -> Option<Behaviour> {
        let is_over = || stop.load(Ordering::Relaxed);
        let parts = board.footprints.iter().map(|f| (f.reference().to_owned(), f.value().to_owned())).collect();
        let nets = board.nets.iter().map(ToString::to_string).collect();
        let pace = Ok(Pace::default());
        let mut out = Behaviour { report: Err(String::new()), ways: Vec::new(), edges: Vec::new(), pace, parts, nets };
        let board = match filled(board) {
            Ok(board) => board,
            Err(why) => {
                out.report = Err(why.into());
                return Some(out);
            }
        };
        if is_over() {
            return None;
        }
        out.report = Report::of(board.clone(), design, settings).map_err(String::from);
        if is_over() {
            return None;
        }
        if let Ok(report) = &out.report {
            out.pace = Pace::of(&board, design, settings, report.story.as_ref(), stop)?;
        }
        let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
        out.edges = edges(&advisor, &board, stop);
        if is_over() {
            return None;
        }
        out.ways = ways(&advisor, &board, stop);
        (!is_over()).then_some(out)
    }
}

/// Plain logic, which has no eye but edges.
fn is_logic(bus: Bus) -> bool {
    matches!(bus, Bus::Clock | Bus::Spi | Bus::Qspi | Bus::SdCard | Bus::Rgmii)
}

fn edges(advisor: &Advisor, board: &Board, stop: &AtomicBool) -> Vec<Edge> {
    // Each line once, also if resistors cut it into several nets.
    let mut lines: BTreeMap<u32, NetId> = BTreeMap::new();
    for net in (0..board.nets.len() as u32).map(NetId) {
        let own = advisor.intent.net(net);
        if is_logic(own.bus) {
            lines.entry(own.line).or_insert(net);
        }
    }
    let how = |s: &Step| {
        let shape = s.shape();
        shape.over.max(shape.back) + if shape.is_twice { 1.0 } else { 0.0 }
    };
    let mut out = Vec::new();
    for &net in lines.values() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let all = steps(advisor, board, net, Some(Drive::usual(advisor, net)));
        let Some(worst) = all.iter().max_by(|a, b| how(a).total_cmp(&how(b))) else { continue };
        let shape = worst.shape();
        out.push(Edge { net, from: worst.from, to: worst.to, over: shape.over, is_wild: shape.is_wild() });
    }
    out
}

fn ways(advisor: &Advisor, board: &Board, stop: &AtomicBool) -> Vec<Way> {
    let eyes = Eyes::new(advisor, board, |_| None);
    let sights = eyes.sights(|_| !stop.load(Ordering::Relaxed));
    let way = |s: &ecad_channel::Sight| Way {
        net: s.nets[0],
        from: s.from,
        to: s.to,
        bus: advisor.intent.net(s.nets[0]).bus.needs().name,
        height: s.height(),
        limit: s.traffic.limit.map(|l| l.volts),
    };
    sights.iter().map(way).collect()
}
