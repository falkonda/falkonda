//! What does not work on a sheet of metal.

use crate::Metal;
use crate::rules::{OWN, rules};
use ecad_board::{Beside, Board, Layer, PadKind, ViaKind};
use ecad_drc::Decisions;
use ecad_isolation::{Carries, circuits};
use ecad_roles::Roles;
use ecad_sexpr::NodeId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A via or a plated hole, which touches the metal.
    Plated,
    /// A part with legs, which touch it.
    Legs,
    /// Copper or parts on the back.
    Back,
    /// Copper too close to where the metal lies bare, or a hole that is too small.
    Bare,
}

/// Something that would short to the metal, or that no factory makes on it.
#[derive(Clone, PartialEq, Debug)]
pub struct Fault {
    pub kind: Kind,
    /// What it is, and what would be right.
    pub text: String,
    pub nodes: Vec<NodeId>,
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// So many names are told at most.
const FEW: usize = 6;

fn listed(names: &[&str]) -> String {
    match names.len() {
        0..=FEW => names.join(", "),
        n => format!("{} and {} more", names[..FEW].join(", "), n - FEW),
    }
}

/// Looks at a board on metal, whatever its own rules say. Empty if there is no metal in it.
pub fn check(board: &Board) -> Vec<Fault> {
    if Metal::of(board).is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut add = |kind, text: String, nodes: Vec<NodeId>| out.push(Fault { kind, text, nodes });
    let vias: Vec<NodeId> = board.vias.iter().filter(|v| v.kind != ViaKind::Micro || v.bottom == Layer::B_CU).map(|v| v.node).collect();
    if !vias.is_empty() {
        let n = count(vias.len(), "via goes", "vias go");
        add(Kind::Plated, format!("{n} through the aluminium and would short to it. Lead the tracks on the front, or over a resistor of 0 ohm"), vias);
    }
    let with = |is: &dyn Fn(&ecad_board::Footprint) -> bool| -> Vec<&ecad_board::Footprint> { board.footprints.iter().filter(|f| is(f)).collect() };
    let nodes = |all: &[&ecad_board::Footprint]| all.iter().map(|f| f.node).collect::<Vec<NodeId>>();
    let names = |all: &[&ecad_board::Footprint]| listed(&all.iter().map(|f| f.reference()).collect::<Vec<_>>());
    let is_hole = |f: &ecad_board::Footprint| f.pads.iter().filter(|p| !p.number.is_empty() && p.net != ecad_board::NetId::NONE).count() == 0;
    let is_plated = |f: &ecad_board::Footprint| f.pads.iter().any(|p| p.kind == PadKind::ThroughHole);
    let legs = with(&|f| is_plated(f) && !is_hole(f));
    if !legs.is_empty() {
        let has = if legs.len() == 1 { "has a leg or a plated hole that" } else { "have legs or plated holes that" };
        let text = format!("{} {has} would short to the aluminium. Take a part without legs", names(&legs));
        add(Kind::Legs, text, nodes(&legs));
    }
    let holes = with(&|f| is_plated(f) && is_hole(f));
    if !holes.is_empty() {
        let text = format!("The holes {} are plated, and factories don't plate them on aluminium. Take the same hole without copper", names(&holes));
        add(Kind::Plated, text, nodes(&holes));
    }
    let tracks: Vec<NodeId> = board.tracks.iter().filter(|t| t.layer == Layer::B_CU).map(|t| t.node).collect();
    let areas = board.zones.iter().filter(|z| z.keepout.is_none() && z.layers.contains(Layer::B_CU)).map(|z| z.node);
    let copper: Vec<NodeId> = tracks.into_iter().chain(areas).collect();
    if !copper.is_empty() {
        let n = count(copper.len(), "track or area lies", "tracks and areas lie");
        add(Kind::Back, format!("{n} on the back, where the aluminium is. There is copper only on the front"), copper);
    }
    let back = with(&|f| f.side == Layer::B_CU && f.pads.iter().any(|p| p.kind != PadKind::Mechanical));
    if !back.is_empty() {
        let is = if back.len() == 1 { "is" } else { "are" };
        add(Kind::Back, format!("{} {is} on the back, where the aluminium is. Move them to the front", names(&back)), nodes(&back));
    }
    // The same rules as in the file, for a board that has none.
    let mut looked_at = board.clone();
    looked_at.beside = Beside { rules: Some(format!("(version 1)\n{}", rules()).into()), ..Beside::default() };
    let found = ecad_drc::check_with(looked_at, None, &Decisions::default(), false);
    for (words, one, many, right) in [
        ("edge", "piece of copper is", "pieces of copper are", "too close to the edge, where the aluminium lies bare. Keep 0.8 mm"),
        ("screw", "piece of copper is", "pieces of copper are", "where the head of a screw presses. A scratch in the mask would short it to the aluminium. Keep 1.9 mm around a hole for M3"),
        ("from holes", "piece of copper is", "pieces of copper are", "too close to a hole, where the aluminium lies bare. Keep 0.5 mm"),
        ("drilled", "hole is", "holes are", "smaller than what can be drilled into aluminium. PCBWay drills from 0.8 mm, JLCPCB from 0.65 mm"),
    ] {
        let is_it = |f: &&ecad_drc::Finding<ecad_drc::Kind>| f.rule.as_deref().is_some_and(|r| r.contains(OWN) && r.contains(words));
        let all: Vec<_> = found.findings.iter().filter(is_it).collect();
        if !all.is_empty() {
            let nodes = all.iter().flat_map(|f| f.items.iter().map(|i| i.node)).collect();
            add(Kind::Bare, format!("{} {right}", count(all.len(), one, many)), nodes);
        }
    }
    out
}

/// What somebody has to know before such a board is made. Nothing on it is wrong.
pub fn warnings(board: &Board) -> Vec<String> {
    let Some(metal) = Metal::of(board) else { return Vec::new() };
    let circuits = circuits(board, &Roles::of(board));
    let volts = circuits.all.iter().filter_map(|c| match c.carries {
        Carries::Mains { volts, .. } => Some(volts),
        _ => None,
    });
    let volts = volts.fold(0.0, f64::max);
    if volts == 0.0 {
        return Vec::new();
    }
    vec![format!(
        "The mains ({volts} V) lie on only {} mm of insulation above the aluminium. JLCPCB names 3000 V for its material, not for \
         the finished board; ask the factory to test yours. That is not enough to let people touch the metal: earth it, or cover \
         it, and have someone qualified check the lamp",
        metal.insulation
    )]
}
