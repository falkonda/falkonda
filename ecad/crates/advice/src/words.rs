//! Words for people who plug in, press or measure: whether they stand at the right pin, and whether there are
//! any. A battery the wrong way round destroys a board, or burns.

use ecad_say::{Said, say};
use crate::text::list;
use ecad_arrange::signs::{self, Sign, half_marked, straighten, strays};
use ecad_board::{Board, NetId};
use ecad_guide::{Fix, Level, Tip};
use ecad_roles::{Kind, Roles};
use ecad_sexpr::NodeId;
use ecad_shape::closed::board_area;

const MAX_ERROR: i32 = 20_000;

pub(crate) fn words(board: &Board, roles: &Roles) -> Vec<Tip> {
    let mut tips = wrong(board, roles);
    tips.extend(half(board, roles));
    tips.extend(blank(board, roles));
    tips
}

/// Words that are read for another pin than they mean.
fn wrong(board: &Board, roles: &Roles) -> Vec<Tip> {
    let part = |n: NodeId| board.footprints.iter().find(|f| f.node == n);
    let name = |n: NodeId| part(n).map_or("", |f| f.reference());
    let net = |[f, pad]: [NodeId; 2]| {
        let net = part(f).and_then(|f| f.pads.iter().find(|p| p.node == pad)).map_or(NetId::NONE, |p| p.net);
        if net == NetId::NONE { say!("not connected") } else { Said::name(board.nets[net.0 as usize].rsplit('/').next().unwrap_or("").to_owned()) }
    };
    strays(board, roles).into_iter().map(|s| {
        let other = name(s.at[0]);
        let harm = match s.is_sign {
            true => say!("Who goes by that connects a battery or a supply the wrong way round."),
            false => say!("Who goes by that connects or measures the wrong thing."),
        };
        let meant = s.means.map(|m| say!("It seems to be meant for {}, which is {}.", name(m[0]), net(m)));
        let says = [meant, Some(harm)].into_iter().flatten().fold(say!("The pin there is {}.", net(s.at)), |says, s| says.then(s, " "));
        let level = if s.is_sign { Level::Problem } else { Level::Advice };
        let at = board.texts.iter().find(|t| t.node == s.text).map(|t| t.position);
        let tip = Tip::new("word-at-wrong-pin", level, say!("\"{}\" stands at {other}", s.word)).says(says);
        let tip = tip.about([s.text, s.at[0]]);
        let tip = at.into_iter().fold(tip, Tip::at);
        let mut moved = board.clone();
        let mut is_good = false;
        let tried = moved.edit(say!("Move"), |e| {
            is_good = straighten(e, &s)?;
            Ok(())
        });
        match s.means.filter(|_| tried.is_ok() && is_good) {
            Some(means) => tip.fix(Fix::board(&say!("Move it to {}", name(means[0])), move |e| straighten(e, &s).map(|_| ()))),
            None => tip.fix(Fix::board(say!("Take it away"), move |e| e.delete(&[s.text]))),
        }
    }).collect()
}

/// Connectors with a plus but no minus, or the other way round.
fn half(board: &Board, roles: &Roles) -> Option<Tip> {
    // A sign that stands at another part is told already, and moving it back is the better repair.
    let told: Vec<NodeId> = strays(board, roles).iter().filter(|s| s.is_sign).filter_map(|s| Some(s.means?[0])).collect();
    let mut all = half_marked(board, roles);
    all.retain(|s| !told.contains(&s.part));
    let name = |s: &Sign| board.footprints.iter().find(|f| f.node == s.part).map_or("", |f| f.reference());
    let names: Vec<&str> = all.iter().map(name).collect();
    let is_plus = |s: &Sign| s.pins[0].1 == "+";
    let title = match &all[..] {
        [] => return None,
        [one] if is_plus(one) => say!("Only minus is marked at {}", names[0]),
        [_] => say!("Only plus is marked at {}", names[0]),
        _ => say!("Only one of plus and minus is marked at {} connectors", all.len()),
    };
    let says = say!("One sign alone is easily missed or read for the wrong pin, and a supply the wrong way round destroys parts. A sign is missing at {}.", list(&names));
    let nodes: Vec<NodeId> = all.iter().map(|s| s.part).collect();
    let print = match &all[..] {
        [one] if is_plus(one) => say!("Print the plus"),
        [_] => say!("Print the minus"),
        _ => say!("Print the missing signs"),
    };
    let roles = roles.clone();
    Some(Tip::new("half-marked", Level::Advice, title).says(says).about(nodes).fix(Fix::board(&print, move |e| signs::print(e, &roles, &all).map(|_| ()))))
}

/// Connectors, buttons and lights that nothing is printed at.
fn blank(board: &Board, roles: &Roles) -> Option<Tip> {
    let closed = board_area(board, MAX_ERROR);
    let mut all = signs::signs(board, roles);
    // Parts that wait beside the board have no place yet.
    let on_board = |s: &Sign| board.footprints.iter().find(|f| f.node == s.part).is_some_and(|f| closed.area.contains(f.transform.translate));
    all.retain(|s| closed.is_good && on_board(s));
    let is_seen = |s: &Sign| board.footprints.iter().zip(&roles.parts).any(|(f, r)| f.node == s.part && matches!(r.kind, Kind::Switch | Kind::Led));
    let needed: Vec<&Sign> = all.iter().filter(|s| s.is_polar || !s.pins.is_empty() || is_seen(s)).collect();
    let name = |s: &&Sign| board.footprints.iter().find(|f| f.node == s.part).map_or("", |f| f.reference());
    let names: Vec<&str> = needed.iter().map(name).collect();
    let polar: Vec<&str> = needed.iter().filter(|s| s.is_polar).map(name).collect();
    let title = match (&polar[..], &names[..]) {
        (_, []) => return None,
        ([one], _) => say!("Nothing printed says which pin of {one} is plus"),
        ([_, _, ..], _) => say!("Nothing printed says where plus is at {} connectors", polar.len()),
        (_, [one]) => say!("Nothing printed says what {one} is for"),
        _ => say!("Nothing printed says what {} connectors, buttons and lights are for", names.len()),
    };
    let says = say!("Who holds the board in hand sees only names such as {}. The words for the pins are known from the schematic: + and -, GND, TX, RESET. Without them: {}.", names[0], list(&names));
    let nodes: Vec<NodeId> = needed.iter().map(|s| s.part).collect();
    let roles = roles.clone();
    Some(Tip::new("no-words", Level::Advice, title).says(says).about(nodes).fix(Fix::board(say!("Print them"), move |e| signs::print(e, &roles, &all).map(|_| ()))))
}

