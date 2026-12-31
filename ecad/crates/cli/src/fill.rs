use ecad_board::{Board, Layer, Zone};
use ecad_sexpr::NodeId;
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

/// `ecad fill BOARD [--only AREA...] [-o FILE]`
pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (mut out, mut names) = (file, None);
    let mut words = options.iter().copied();
    while let Some(word) = words.next() {
        match (word, &mut names) {
            ("-o", _) => out = words.next().ok_or("expected a file after -o")?,
            ("--only", names) => *names = Some(Vec::new()),
            (_, Some(names)) if !word.starts_with("--") => names.push(word),
            _ => return Err(format!("unknown option {word}").into()),
        }
    }
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let start = Instant::now();
    let new = match names {
        None => ecad_fill::refill(board.clone()),
        Some(names) => {
            let chosen = named(&board, &names)?;
            eprintln!("only {}", list(&board, &chosen));
            ecad_fill::refill_only(board.clone(), &chosen)
        }
    };
    let found = start.elapsed();
    let before = teardrops(&board);
    board.edit("Fill zones", |e| new.store(e))?;
    let took = start.elapsed();
    if !new.made_room.is_empty() {
        eprintln!("others had to make room: {}", list(&board, &new.made_room.iter().copied().collect()));
    }
    if !new.is_empty() || out != file {
        crate::files::save(&board, out)?;
    }
    let zones = board.zones.iter().filter(|z| z.keepout.is_none() && z.teardrop.is_none());
    let zones: HashSet<NodeId> = zones.map(|z| z.node).collect();
    let changed = new.zones.iter().filter(|(node, _)| zones.contains(node)).count();
    eprint!("{changed} of {} zones changed", zones.len());
    let (now, added) = (teardrops(&board), new.teardrops.iter().filter(|(flare, _)| !flare.is_mask()).count());
    if before + now > 0 {
        eprint!(", {now} teardrops ({added} new, {} gone)", before + added - now);
    }
    eprintln!(", copper found in {found:.1?}, all done in {took:.1?}");
    Ok(ExitCode::SUCCESS)
}

/// How many teardrops a board has, not counting the openings of the solder mask over them.
fn teardrops(board: &Board) -> usize {
    let is_one = |z: &&Zone| z.teardrop.is_some() && z.layers.iter().any(Layer::is_copper);
    board.zones.iter().filter(is_one).count()
}

/// The areas of these names. A name is that of the area, of its net, of a layer, or NET@LAYER.
fn named(board: &Board, names: &[&str]) -> Result<HashSet<NodeId>, String> {
    let mut all = HashSet::new();
    if names.is_empty() {
        return Err("say which: the name of an area, of a net or of a layer, or NET@LAYER".to_owned());
    }
    for name in names {
        let is_on = |z: &Zone, name: &str| {
            let own = |l: Layer| board.layers.iter().find(|d| d.layer == l).and_then(|d| d.user_name.as_deref());
            z.layers.iter().any(|l| l.name() == name || own(l) == Some(name))
        };
        let is_net = |z: &Zone, name: &str| {
            let net = board.nets.get(z.net.0 as usize).filter(|n| !n.is_empty());
            net.is_some_and(|n| n == name || n.rsplit('/').next() == Some(name))
        };
        let is_it = |z: &&Zone| {
            let both = name.rsplit_once('@').is_some_and(|(net, layer)| is_net(z, net) && is_on(z, layer));
            both || !z.name.is_empty() && z.name == *name || is_net(z, name) || is_on(z, name)
        };
        let areas = board.zones.iter().filter(|z| z.keepout.is_none() && z.teardrop.is_none());
        let found: Vec<NodeId> = areas.filter(is_it).map(|z| z.node).collect();
        if found.is_empty() {
            return Err(format!("no area has the name, net or layer {name}"));
        }
        all.extend(found);
    }
    Ok(all)
}

/// What some areas are called.
fn list(board: &Board, some: &HashSet<NodeId>) -> String {
    let says = |z: &Zone| {
        let layers: Vec<String> = z.layers.iter().map(Layer::name).collect();
        let name = if z.name.is_empty() { &board.nets[z.net.0 as usize] } else { &z.name };
        format!("{}@{}", if name.is_empty() { "(no net)" } else { name }, layers.join(","))
    };
    board.zones.iter().filter(|z| some.contains(&z.node)).map(says).collect::<Vec<_>>().join(", ")
}
