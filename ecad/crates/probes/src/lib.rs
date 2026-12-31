//! Tests a finished board with needles: which spot of each net a needle can touch, how many nets are reached, and
//! new spots for those that are not.
//!
//! Two machines do it. A bed of needles touches all nets at once, which takes seconds but needs a frame made for the
//! board. Needles that fly touch a few at a time and need no frame.

mod add;
mod choose;
mod settle;
mod spots;

pub use add::{LABEL, add, list, put};

use choose::Chosen;
use ecad_board::{Board, Layer, NetId, PadKind};
use ecad_geom::{Nm, Pt};
use ecad_intent::Intent;
use ecad_roles::{NetKind, Roles};
use ecad_route::{Router, Settings};
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_shape::closed::board_outline;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MM: f64 = 1e6;
pub(crate) const ERROR: Nm = 5_000;

/// What touches the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Machine {
    #[default]
    Bed,
    Flying,
}

/// Which sides it touches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sides {
    #[default]
    Back,
    Front,
    Both,
}

impl Sides {
    pub fn layers(self) -> &'static [Layer] {
        match self {
            Sides::Back => &[Layer::B_CU],
            Sides::Front => &[Layer::F_CU],
            Sides::Both => &[Layer::B_CU, Layer::F_CU],
        }
    }
}

/// What the machine needs, and what may be done for it.
#[derive(Clone, PartialEq, Debug)]
pub struct Wish {
    pub machine: Machine,
    pub sides: Sides,
    /// How wide a spot has to be at least, and how wide new ones are.
    pub smallest: Nm,
    pub new: Nm,
    /// From the middle of a needle to the middle of the next.
    pub apart: Nm,
    /// From the middle of a needle to a part, and to the edge of the board.
    pub to_part: Nm,
    pub to_edge: Nm,
    /// Makes new spots for nets that nothing reaches, with tracks up to this long. None of these if there is none.
    pub add: Option<Nm>,
    /// Nets that need no needle.
    pub without: BTreeSet<String>,
}

impl Wish {
    /// What test houses ask for. See the note `probes` for where the numbers are from.
    pub fn new(machine: Machine) -> Wish {
        let mm = |v: f64| (v * MM) as Nm;
        let (sides, smallest, new, apart, to_part, to_edge) = match machine {
            Machine::Bed => (Sides::Back, 0.9, 1.0, 1.27, 1.27, 3.2),
            Machine::Flying => (Sides::Both, 0.5, 0.8, 0.5, 0.7, 0.5),
        };
        Wish {
            machine,
            sides,
            smallest: mm(smallest),
            new: mm(new),
            apart: mm(apart),
            to_part: mm(to_part),
            to_edge: mm(to_edge),
            add: Some(mm(5.0)),
            without: BTreeSet::new(),
        }
    }
}

/// What a needle stands on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum On {
    /// A pad that is there for it, of this part.
    Spot(String),
    /// The solder of a pin, as `J1.3`.
    Pin(String),
    /// A via that solder mask doesn't cover.
    Via,
    New(New),
}

/// A spot that is new.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct New {
    /// The track to it, if it isn't on one: its ends, how wide it is, and its layer.
    pub track: Option<([Pt; 2], Nm, Layer)>,
    /// Diameter and hole of a via that brings the net to this side.
    pub via: Option<(Nm, Nm)>,
}

/// Needles come in three sizes. The finer they are, the closer they stand, the more they cost and the sooner they
/// break.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Needle {
    Mil50,
    Mil75,
    Mil100,
}

impl Needle {
    pub fn word(self) -> &'static str {
        match self {
            Needle::Mil50 => "50 mil",
            Needle::Mil75 => "75 mil",
            Needle::Mil100 => "100 mil",
        }
    }

    /// How close the middles of two may be, as their sleeves need room in the frame.
    pub fn apart(self, other: Needle) -> Nm {
        use Needle::*;
        match (self.min(other), self.max(other)) {
            (Mil100, _) => 2_093_000,
            (Mil75, Mil100) => 1_915_000,
            (Mil75, _) => 1_740_000,
            (Mil50, Mil100) => 1_712_000,
            (Mil50, Mil75) => 1_537_000,
            (Mil50, _) => 1_270_000,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Probe {
    pub net: NetId,
    pub at: Pt,
    pub side: Layer,
    /// How wide what it stands on is.
    pub wide: Nm,
    pub on: On,
    /// The largest that fits between its neighbours. Needles that fly have none.
    pub needle: Option<Needle>,
}

/// Why no needle reaches a net.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    /// The person says so.
    Left,
    /// One of a fast pair, or a line with an impedance, where a new spot would do harm.
    Fast,
    /// There is a place, but it is too close to a needle for another net.
    Crowded,
    /// It is too close to this part.
    Part(String),
    Edge,
    /// It is this wide, in thousandths of a millimetre.
    Small(i32),
    /// Solder mask covers its vias.
    Covered,
    /// The hole of its via is too wide for a needle.
    Hole,
    /// Nothing of it is on this side.
    Inside,
    /// A new spot was looked for, too.
    Full,
    /// A new spot would cut an area of copper in two.
    Cuts,
}

impl Why {
    pub fn words(&self) -> String {
        match self {
            Why::Left => "you left it out".to_owned(),
            Why::Fast => "a fast line, which a new spot would harm".to_owned(),
            Why::Crowded => "too close to another needle".to_owned(),
            Why::Part(p) => format!("too close to {p}"),
            Why::Edge => "too close to the edge".to_owned(),
            Why::Small(w) => format!("only {:.2} mm wide", f64::from(*w) / 1000.0),
            Why::Covered => "its vias are under solder mask".to_owned(),
            Why::Hole => "the hole of its via is too wide".to_owned(),
            Why::Inside => "nothing of it is on this side".to_owned(),
            Why::Cuts => "a new spot would cut an area of copper in two".to_owned(),
            Why::Full => "no room for a new spot".to_owned(),
        }
    }
}

/// Where the needles go.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    pub probes: Vec<Probe>,
    /// Nets that join two pads at least.
    pub nets: usize,
    /// Those that no needle reaches.
    pub missed: Vec<(NetId, Why)>,
    /// Grounds and supplies that should have more needles, with how many they have and should have.
    pub few: Vec<(NetId, usize, usize)>,
    /// Parts that are so tall on the side of the needles that the frame has to be milled out for them.
    pub tall: Vec<(String, f64)>,
    /// Holes without copper that pins of the frame could go into.
    pub holes: usize,
}

impl Plan {
    pub fn reached(&self) -> usize {
        self.nets - self.missed.len()
    }

    pub fn new_spots(&self) -> usize {
        self.probes.iter().filter(|p| matches!(p.on, On::New(_))).count()
    }

    /// The nets that no needle reaches, by the reason.
    pub fn missed_by_reason(&self) -> BTreeMap<&Why, Vec<NetId>> {
        let mut out: BTreeMap<&Why, Vec<NetId>> = BTreeMap::new();
        self.missed.iter().for_each(|(net, why)| out.entry(why).or_default().push(*net));
        out
    }

    /// How many needles of each size: `40 of 100 mil`.
    pub fn sizes(&self) -> Vec<String> {
        let count = |n: Needle| (self.probes.iter().filter(|p| p.needle == Some(n)).count(), n);
        let all = [Needle::Mil100, Needle::Mil75, Needle::Mil50].map(count);
        all.into_iter().filter(|a| a.0 > 0).map(|(c, n)| format!("{c} of {}", n.word())).collect()
    }

    /// In one sentence.
    pub fn says(&self) -> String {
        if self.nets == 0 {
            return "No net joins two pads".to_owned();
        }
        let share = 100.0 * self.reached() as f64 / self.nets as f64;
        // 99.6 is not all.
        let share = if self.missed.is_empty() { 100.0 } else { share.min(99.0).floor() };
        format!("Needles reach {} of {} nets, {share:.0} %", self.reached(), self.nets)
    }
}

/// How many needles a net should have. A frame feeds the board through them. Those that fly measure it without
/// power, one net at a time.
fn wanted(machine: Machine, kind: NetKind) -> usize {
    match kind {
        _ if machine == Machine::Flying => 1,
        NetKind::Ground => 4,
        NetKind::Supply => 2,
        _ => 1,
    }
}

/// So far from each other are the needles of a supply, the first if there is room.
const FAR: [Nm; 3] = [25_000_000, 10_000_000, 4_000_000];

fn take(router: &mut Router, chosen: &mut Chosen, new: Probe) {
    if let On::New(n) = &new.on {
        router.take_room(new.net, new.side, new.at, new.wide, n.track, n.via.is_some());
    }
    chosen.take(new);
}

/// Finds a place for a needle on each net.
pub fn plan(board: &Board, wish: &Wish) -> Plan {
    let mut pads: BTreeMap<NetId, usize> = BTreeMap::new();
    for p in board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.net != NetId::NONE) {
        *pads.entry(p.net).or_default() += 1;
    }
    let nets: Vec<NetId> = pads.into_iter().filter(|p| p.1 > 1).map(|p| p.0).collect();
    let is_left = |n: &NetId| {
        let name = &board.nets[n.0 as usize];
        wish.without.contains(name) || wish.without.contains(name.trim_start_matches('/'))
    };
    let kind = |n: NetId| NetKind::of_name(&board.nets[n.0 as usize]).unwrap_or(NetKind::Signal);
    let field = spots::Field::new(board, wish);
    let mut found = Plan { nets: nets.len(), holes: holes(board), tall: field.tall(), ..Plan::default() };

    let (left, nets): (Vec<NetId>, Vec<NetId>) = nets.into_iter().partition(is_left);
    found.missed.extend(left.into_iter().map(|n| (n, Why::Left)));
    let (there, mut why) = field.there(&nets);
    let mut chosen = Chosen::new(wish, &nets, there);
    chosen.each_one();
    let open: Vec<NetId> = nets.iter().copied().filter(|n| !chosen.has(*n)).collect();
    chosen.more(kind);
    let is_few = |c: &Chosen, n: &NetId| c.count(*n) < wanted(wish.machine, kind(*n));
    if let Some(reach) = wish.add.filter(|_| nets.iter().any(|n| is_few(&chosen, n))) {
        let places = Places::new(board);
        let rules = Rules::load(board, &places);
        let intent = Intent::of(board, &Roles::of(board), &rules);
        let places = Places::with_rules(board, &rules);
        let mut router = Router::new(rules.on(board, &places), Settings::default());
        for net in open {
            let line = intent.net(net);
            if line.partner.is_some() || line.ohms.is_some() {
                why.insert(net, Why::Fast);
                continue;
            }
            match field.new_spot(&router, net, reach, 0, &chosen) {
                Some(new) => take(&mut router, &mut chosen, new),
                None => _ = why.insert(net, Why::Full),
            }
        }
        // Then more for grounds and supplies, in other corners of the board.
        for &net in nets.iter().filter(|n| wanted(wish.machine, kind(**n)) > 1) {
            while chosen.has(net) && is_few(&chosen, &net) {
                let new = FAR.iter().find_map(|far| field.new_spot(&router, net, reach, *far, &chosen));
                let Some(new) = new else { break };
                take(&mut router, &mut chosen, new);
            }
        }
    }
    for &net in &nets {
        let (has, wants) = (chosen.count(net), wanted(wish.machine, kind(net)));
        if has == 0 {
            // It had a place if nothing says why not.
            found.missed.push((net, why.remove(&net).unwrap_or(Why::Crowded)));
        } else if has < wants {
            found.few.push((net, has, wants));
        }
    }
    found.probes = chosen.done();
    settle::settle(board, &mut found);
    found.missed.sort();
    found
}

/// Holes for the pins that hold the board in the frame.
fn holes(board: &Board) -> usize {
    let is_it = |p: &&ecad_board::Pad| {
        p.kind == PadKind::Mechanical && p.drill.is_some_and(|d| !d.slot && (2_000_000..=4_500_000).contains(&d.size.x))
    };
    board.footprints.iter().flat_map(|f| &f.pads).filter(is_it).count()
}

pub(crate) fn outline(board: &Board) -> ecad_poly::PolySet {
    board_outline(board, ERROR).area
}
