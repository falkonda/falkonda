//! How good the tracks of a board are for its currents and signals. A board can keep all its rules and still have a supply that
//! is too thin, a fast signal without a way back, or lines of a bus that go all over the place.
//!
//! [`Quality::of`] measures one board, whoever laid it, so that tracks of people and of programs can be compared:
//! the same judge with the same limits. Where a limit comes from stands beside it, see [`Fault::basis`].

mod groups;
mod words;

pub use groups::Group;

use ecad_advice::{Advisor, Carried, Loop};
use ecad_board::{Board, Layer, NetId, Track};
use ecad_geom::Pt;
use ecad_roles::NetKind;
use ecad_rules::{Item, Kind, Rules};
use ecad_shape::Places;
use std::collections::BTreeMap;

/// What people and rules say about a limit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Basis {
    /// The rules of the board ask for it.
    Rule,
    /// Worked out, with a limit that tables or books give.
    Calculated,
    /// Our own opinion.
    Opinion,
}

impl Basis {
    pub fn name(self) -> &'static str {
        match self {
            Basis::Rule => "rule of the board",
            Basis::Calculated => "calculated",
            Basis::Opinion => "our opinion",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Fault {
    /// Tracks of a supply get more than 20 °C warmer than the board. Usual tables are made for 10 to 20.
    TooWarm,
    /// More than 5 % of a supply is lost on the way.
    LosesVolts,
    /// The current of a fast signal has to go around so far that 10 % of the signal is thrown back, 5 % of a clock.
    WayBack,
    /// A length out of the range that rules give, or lines of a pair more than 0.25 mm apart where no rule does.
    Length,
    /// Tracks make the loop through a capacitor too large, with parts that are near enough.
    Capacitor,
    /// A quick track beside a crystal or the feedback of a regulator gives it more than 50 mV.
    Noise,
    /// A pair of a fast signal lies side by side for less than 60 % of its way.
    PairApart,
}

impl Fault {
    pub const ALL: [Fault; 7] = [Fault::TooWarm, Fault::LosesVolts, Fault::WayBack, Fault::Length, Fault::Capacitor, Fault::Noise, Fault::PairApart];

    pub fn basis(self) -> Basis {
        match self {
            Fault::Length => Basis::Rule,
            Fault::TooWarm | Fault::WayBack | Fault::Capacitor => Basis::Calculated,
            Fault::LosesVolts | Fault::Noise | Fault::PairApart => Basis::Opinion,
        }
    }
}

/// So much of a fast pair should lie side by side.
const TOGETHER: f64 = 0.6;
/// The lines of a pair are side by side if there is at most this between their edges, in millimetres, or what the rules of the
/// board ask for, if that is more.
const BESIDE: f64 = 0.3;
/// Shorter pairs have no room to lie together, in millimetres.
const SHORT: f64 = 5.0;

/// Two lines that carry one signal.
#[derive(Clone, PartialEq, Debug)]
pub struct Pair {
    pub nets: [NetId; 2],
    /// Of the first one, in millimetres, and how much of that has the other one beside it.
    pub length: f64,
    pub together: f64,
    pub is_fast: bool,
}

/// What a board is like. Lengths are in millimetres.
#[derive(Clone, Debug, Default)]
pub struct Quality {
    pub supplies: Vec<Carried>,
    /// Fast signals that have tracks, with how much worse than bearable their way back is at its worst place.
    pub fast: Vec<(NetId, f64)>,
    pub fast_vias: usize,
    pub pairs: Vec<Pair>,
    /// How many lengths are asked for, and those of them that are wrong.
    pub lengths: usize,
    pub wrong: Vec<NetId>,
    pub groups: Vec<Group>,
    pub loops: Vec<Loop>,
    pub noisy: Vec<String>,
    /// Without those between areas of the ground.
    pub vias: usize,
    /// Connections that the nets of the board need, without the ground.
    pub connections: usize,
    /// All that is wrong, each with a sentence for people.
    pub faults: Vec<(Fault, String)>,
}

pub(crate) fn mm(t: &Track) -> f64 {
    t.start.distance(t.end) / 1e6
}

/// Points on a track, at most 0.1 mm from each other, and how much of it each stands for.
pub(crate) fn along(t: &Track) -> impl Iterator<Item = (Pt, f64)> + '_ {
    let count = (mm(t) / 0.1).ceil().max(1.0) as usize;
    let at = move |i: usize| t.start.vec() + (t.end - t.start).vec().scaled((i as f64 + 0.5) / count as f64);
    (0..count).map(move |i| (at(i).round(), mm(t) / count as f64))
}

/// From a point to the middle line of a track.
pub(crate) fn from_line(p: Pt, t: &Track) -> f64 {
    let (a, d, p) = (t.start.vec(), (t.end - t.start).vec(), p.vec());
    let long = d.x * d.x + d.y * d.y;
    let part = (((p.x - a.x) * d.x + (p.y - a.y) * d.y) / long.max(1.0)).clamp(0.0, 1.0);
    let off = a + d.scaled(part) - p;
    off.x.hypot(off.y)
}

fn pairs(board: &Board, rules: &Rules, advisor: &Advisor) -> Vec<Pair> {
    /// Lines are drawn on a grid, so that they can be a little further apart than asked for.
    const ROUNDED: f64 = 1.05;
    let places = Places::new(board);
    let checker = rules.on(board, &places);
    let mut of: BTreeMap<(NetId, Layer), Vec<&Track>> = BTreeMap::new();
    board.tracks.iter().for_each(|t| of.entry((t.net, t.layer)).or_default().push(t));
    let one = |(p, n): (NetId, NetId)| {
        let own = board.tracks.iter().filter(|t| t.net == p);
        let mut pair = Pair { nets: [p, n], length: 0.0, together: 0.0, is_fast: advisor.intent.net(p).bus.is_fast() };
        let mut asked: BTreeMap<Layer, f64> = BTreeMap::new();
        for t in own {
            pair.length += mm(t);
            let Some(others) = of.get(&(n, t.layer)) else { continue };
            let gap = *asked.entry(t.layer).or_insert_with(|| {
                let gap = checker.eval(Kind::PairGap, Item::Track(t), Some(Item::Track(others[0])), Some(t.layer)).and_then(|l| l.range.opt);
                gap.map_or(0.0, |g| g as f64 * ROUNDED).max(BESIDE * 1e6)
            });
            let is_near = |at: Pt| others.iter().any(|o| from_line(at, o) - f64::from(t.width + o.width) / 2.0 < gap);
            pair.together += along(t).filter(|(at, _)| is_near(*at)).map(|a| a.1).sum::<f64>();
        }
        (pair.length > 0.0 && board.tracks.iter().any(|t| t.net == n)).then_some(pair)
    };
    advisor.intent.pairs().filter_map(one).collect()
}

impl Quality {
    /// Measures a board whose areas are filled.
    pub fn of(board: &Board) -> Quality {
        let rules = Rules::load(board, &Places::new(board));
        let advisor = Advisor::new(board, &rules);
        let has_tracks = |n: NetId| board.tracks.iter().any(|t| t.net == n);
        let is_ground = |n: NetId| advisor.roles.kind(n) == NetKind::Ground;
        let nets = || (0..board.nets.len() as u32).map(NetId).filter(|&n| n != NetId::NONE);
        let fast: Vec<NetId> = nets().filter(|&n| advisor.intent.net(n).bus.is_fast() && has_tracks(n)).collect();
        let harm = |&n: &NetId| (n, advisor.troubles(n).first().map_or(0.0, |t| t.part / t.bearable));
        let wants: Vec<_> = ecad_tune::wants(board, &ecad_tune::Ask::Rules).into_iter().filter(|w| !w.is_open).collect();
        let pads = |n: NetId| advisor.roles.nets[n.0 as usize].pads.len();
        let mut out = Quality {
            supplies: advisor.carried(board),
            fast_vias: board.vias.iter().filter(|v| fast.contains(&v.net)).count(),
            fast: fast.iter().map(harm).collect(),
            pairs: pairs(board, &rules, &advisor),

            lengths: wants.len(),
            wrong: wants.iter().filter(|w| !w.is_good()).map(|w| w.nets[0]).collect(),
            groups: groups::of(board, &advisor),
            loops: advisor.loops(board),
            noisy: advisor.weak_signals().into_iter().map(|t| t.title.to_string()).collect(),
            vias: board.vias.iter().filter(|v| !is_ground(v.net)).count(),
            connections: nets().filter(|&n| !is_ground(n)).map(|n| pads(n).saturating_sub(1)).sum(),
            faults: Vec::new(),
        };
        out.faults = out.find_faults(board, &advisor);
        out
    }

    /// The same with all areas filled first, as they will be.
    pub fn when_filled(mut board: Board) -> Quality {
        ecad_fill::refill(board.clone()).show(&mut board);
        Quality::of(&board)
    }

    pub fn count(&self, fault: Fault) -> usize {
        self.faults.iter().filter(|f| f.0 == fault).count()
    }
}
