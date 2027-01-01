//! The list of nets says which pins belong together. Everything else gets its net from the copper.

use ecad_say::{say, word};
use super::tree::{Item, length};
use ecad_geom::Nm;
use ecad_import::board::{Board, Net};
use ecad_import::{Level, NetClass, Report};
use std::collections::{BTreeMap, HashMap};

/// A way to route, which a net can have: its name, and the widths of its tracks and vias.
fn styles(root: &[Item]) -> Vec<(String, [Nm; 4])> {
    let Some(s) = root.iter().find(|i| i.is("Styles")) else { return Vec::new() };
    let usual = if s.is_fine { 254.0 } else { 25_400.0 };
    let one = |text: &str| {
        let mut all = text.split(',').map(str::trim);
        let name = all.next()?.to_owned();
        let mut sizes = [0; 4];
        sizes.iter_mut().zip(all).for_each(|(s, t)| *s = length(t, usual));
        (!name.is_empty()).then_some((name, sizes))
    };
    s.text(0).split(':').filter_map(one).collect()
}

/// Gives everything its net, and returns the classes.
pub fn read(root: &[Item], board: &mut Board, report: &mut Report) -> Vec<NetClass> {
    let lists = || root.iter().filter(|i| i.is("NetList")).flat_map(|l| l.all("Net"));
    let mut of: HashMap<(&str, &str), usize> = HashMap::new();
    let mut names: Vec<(String, &str)> = Vec::new();
    for n in lists() {
        // A star in front says that it is not shown.
        let name = ecad_import::letters::net(n.text(0).trim_start_matches('*').trim());
        for c in n.all("Connect") {
            if let Some((part, pin)) = c.text(0).rsplit_once('-') {
                of.insert((part, pin), names.len());
            }
        }
        names.push((name, n.text(1)));
    }
    let found = board.find_nets();
    let is_of_board = |f: &ecad_import::board::Footprint| f.pads.iter().any(|p| of.contains_key(&(f.reference(), p.number.as_str())));
    if !board.footprints.iter().any(is_of_board) {
        if !names.is_empty() {
            report.item(Level::Lost, word!("The list of nets of the file names no pin of the board, so it can't be used"), say!("{} nets", names.len()));
        }
        if found > 0 {
            report.item(Level::Changed, word!("The file has no list of nets. What copper joins is one net now, with a name like Net-(R1-Pad1)"), say!("{found} nets"));
        }
        return Vec::new();
    }
    // What each piece of copper is called, by the pins on it.
    let mut votes: BTreeMap<Net, BTreeMap<usize, usize>> = BTreeMap::new();
    let mut pads = Vec::new();
    for (i, f) in board.footprints.iter().enumerate() {
        for (k, p) in f.pads.iter().enumerate() {
            let Some(own) = of.get(&(f.reference(), p.number.as_str())) else { continue };
            pads.push((i, k, *own));
            if p.net != 0 {
                *votes.entry(p.net).or_default().entry(*own).or_default() += 1;
            }
        }
    }
    let there: std::collections::HashSet<(&str, &str)> = board.footprints.iter().flat_map(|f| f.pads.iter().map(|p| (f.reference(), p.number.as_str()))).collect();
    let mut gone: Vec<String> = of.keys().filter(|k| !there.contains(*k)).map(|(r, p)| format!("{r}-{p}")).collect();
    gone.sort();
    gone.into_iter().for_each(|g| report.item(Level::Lost, word!("Pins in the list of nets that are not on the board"), g));
    let ours: Vec<Net> = names.iter().map(|(n, _)| if n.is_empty() { 0 } else { board.net(n) }).collect();
    for (piece, votes) in &votes {
        let Some((most, _)) = votes.iter().max_by_key(|v| v.1) else { continue };
        board.join_nets(ours[*most], *piece);
        if votes.len() > 1 {
            let all: Vec<&str> = votes.keys().map(|k| names[*k].0.as_str()).collect();
            report.item(Level::Changed, word!("Nets that copper joins on the board, in the original too. The copper has the name of the first"), all.join(", "));
        }
    }
    for (i, k, own) in pads {
        board.footprints[i].pads[k].net = ours[own];
    }
    // Two pads with one number are joined in the part.
    for f in &mut board.footprints {
        let known: HashMap<String, Net> = f.pads.iter().filter(|p| p.net != 0 && !p.number.is_empty()).map(|p| (p.number.clone(), p.net)).collect();
        f.pads.iter_mut().filter(|p| p.net == 0).for_each(|p| p.net = known.get(&p.number).copied().unwrap_or(0));
    }
    board.drop_unused_nets();
    let mut out = Vec::new();
    for (style, [width, size, hole, apart]) in styles(root) {
        let nets: Vec<String> = names.iter().filter(|n| n.1 == style && !n.0.is_empty()).map(|n| n.0.clone()).collect();
        let some = |v: Nm| Some(v).filter(|v| *v > 0);
        out.push(NetClass { name: style, clearance: some(apart), track_width: some(width), via_diameter: some(size), via_hole: some(hole), nets, ..NetClass::default() });
    }
    out
}
